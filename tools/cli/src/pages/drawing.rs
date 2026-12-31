//! A drawing that comes from a file and stands in the page itself. Whoever drew it is outside of the
//! program, and in a page its text could do whatever a page can. So the Kit takes only the elements,
//! the attributes and the values of the lists below and writes the drawing anew. Whatever is on
//! no list is refused with its line, also if a browser would do nothing with it.
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

/// What aiv/html puts into a page. A U+0000 stands where the number of the drawing in its page
/// goes, because the same one can stand there twice.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct Drawing {
    /// The attributes of the first tag, with its size and its class apart from them.
    pub own: String,
    pub size: String,
    pub class: String,
    pub inside: String,
    /// The rules that no attribute can say, each by its class.
    pub rules: BTreeMap<String, String>,
}

/// A larger one is no part of a page. Every visit would load it again.
const MOST: usize = 256 * 1024;
/// How deep the elements of a drawing can stand.
const DEPTH: usize = 64;
/// How many parts a browser may draw for all masks, clips, patterns and filters together, each time
/// that one is used. Chromium draws these in half a second and ten times as many in more than one.
/// With a million times as many it draws nothing for minutes, and so does the page around it.
const AGAIN: usize = 10_000;

const ELEMENTS: &str = "g defs path circle ellipse rect line polyline polygon linearGradient radialGradient stop pattern clipPath mask filter feBlend feColorMatrix feComponentTransfer feComposite feDisplacementMap feDropShadow feFlood feFuncA feFuncB feFuncG feFuncR feGaussianBlur feMerge feMergeNode feMorphology feOffset feTurbulence";
/// Those that say something about the drawing and draw nothing. The words for the page are in Alt.
const SAID: [&str; 3] = ["title", "desc", "metadata"];

/// The attributes that place and shape something.
const SHAPES: &str = "amplitude baseFrequency clipPathUnits cx cy d dx dy exponent filterUnits fr fx fy gradientTransform gradientUnits height in in2 intercept k1 k2 k3 k4 maskContentUnits maskUnits mode numOctaves offset operator pathLength patternContentUnits patternTransform patternUnits points preserveAspectRatio primitiveUnits r radius result rx ry scale seed slope spreadMethod stdDeviation stitchTiles tableValues transform type values viewBox width x x1 x2 xChannelSelector y y1 y2 yChannelSelector";
/// Those that a style can say too. A style becomes one of these, because no page loads a style that
/// stands in it.
const LOOKS: &str = "clip-path clip-rule color color-interpolation color-interpolation-filters display fill fill-opacity fill-rule filter flood-color flood-opacity mask opacity paint-order shape-rendering stop-color stop-opacity stroke stroke-dasharray stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width vector-effect visibility";
/// Those whose value can name another part of the drawing.
const POINTS: [&str; 5] = ["clip-path", "fill", "filter", "mask", "stroke"];
/// What only a stylesheet can say. The values are closed, so all drawings of a site need a few rules.
const RULES: [(&str, &str); 2] = [
    ("isolation", "auto isolate"),
    ("mix-blend-mode", "normal multiply screen overlay darken lighten color-dodge color-burn hard-light soft-light difference exclusion hue saturation color luminosity plus-lighter"),
];
/// What does nothing in a browser and stands in many files.
const IDLE: [&str; 4] = ["version", "baseProfile", "xml:space", "enable-background"];
const FUNCTIONS: &str = "rgb rgba hsl hsla matrix translate scale rotate skewx skewy";

fn listed(list: &str, name: &str) -> bool {
    list.split(' ').any(|own| own == name)
}

/// Why a file is no drawing for a page: the byte where it stops, and what to change.
pub(crate) type Refusal = (usize, String);

struct Element {
    name: String,
    at: usize,
    attributes: Vec<(String, String)>,
    children: Vec<Element>,
}

impl Element {
    fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(own, _)| own == name).map(|(_, value)| value.as_str())
    }
}

/// A rule of a style element: one name, class or id of an element and what it says.
struct Rule {
    tag: String,
    marks: Vec<(char, String)>,
    says: Vec<(String, String)>,
}

impl Rule {
    fn fits(&self, element: &Element) -> bool {
        let classes = || element.get("class").unwrap_or_default().split_ascii_whitespace();
        (self.tag.is_empty() || self.tag == "*" || self.tag == element.name)
            && self.marks.iter().all(|(kind, name)| match kind {
                '#' => element.get("id") == Some(name),
                _ => classes().any(|own| own == name),
            })
    }

    /// Of two rules the one with the greater weight counts, and of two equal ones the later.
    fn weight(&self) -> (usize, usize, usize) {
        let ids = self.marks.iter().filter(|(kind, _)| *kind == '#').count();
        (ids, self.marks.len() - ids, usize::from(!self.tag.is_empty() && self.tag != "*"))
    }
}

pub(crate) fn read(text: &str) -> Result<Drawing, Refusal> {
    if text.len() > MOST {
        return Err((0, format!("The file has {} KB, and each visit of the page would load all of it again. A drawing in a page has at most {} KB. Write html.img for this one.", text.len() / 1024, MOST / 1024)));
    }
    let mut reader = Reader { text, at: 0, styles: Vec::new() };
    let root = reader.document()?;
    let mut rules = Vec::new();
    for (at, style) in &reader.styles {
        rules.extend(sheet(style).map_err(|why| (*at, why))?);
    }
    rules.sort_by_key(Rule::weight);
    let writer = Writer { rules, ids: BTreeSet::new(), used: BTreeSet::new(), found: Drawing::default() };
    writer.root(root)
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// The texts of the style elements, which count for the whole drawing.
    styles: Vec<(usize, String)>,
}

/// What to write in place of an element that the Kit knows and does not take.
fn known(name: &str) -> &'static str {
    match name {
        "script" | "handler" => "It would run code in the page. Take it out.",
        "a" => "It is a link inside a drawing, which nobody sees as one. Take it out, and put html.a around html.inline.",
        "animate" | "animateColor" | "animateMotion" | "animateTransform" | "set" | "mpath" => "It moves the drawing and can change an address. Take it out, and move the drawing with the stylesheet of the page.",
        "foreignObject" => "It holds a part of a page, such as a form. Take it out, and write that part in Aiv.",
        "image" | "feImage" => "It loads another file. Draw it as shapes, or show that file with html.img.",
        "use" | "symbol" | "marker" => "It draws another part again. Export the file with each shape where it shows.",
        "text" | "tspan" | "textPath" | "font" | "tref" => "It is text in a font that the page may not have, and nobody hears it. Export the letters as paths, or write the words in Aiv.",
        "svg" => "It is a drawing inside the drawing. Export the file as one drawing.",
        _ => "The Kit does not know it. Export the file as plain SVG with shapes, gradients, patterns and filters.",
    }
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn refuse<T>(&self, at: usize, why: impl Into<String>) -> Result<T, Refusal> {
        Err((at, why.into()))
    }

    /// Go behind this text, or say what is missing.
    fn behind(&mut self, end: &str, what: &str) -> Result<(), Refusal> {
        match self.rest().find(end) {
            Some(at) => Ok(self.at += at + end.len()),
            None => self.refuse(self.at, format!("{what} has no end.")),
        }
    }

    fn space(&mut self) {
        let left = self.rest().trim_start_matches([' ', '\n', '\r', '\t']).len();
        self.at = self.text.len() - left;
    }

    /// Spaces and comments.
    fn idle(&mut self) -> Result<(), Refusal> {
        loop {
            self.space();
            if !self.rest().starts_with("<!--") {
                return Ok(());
            }
            self.at += 4;
            self.behind("-->", "A comment")?;
        }
    }

    fn document(&mut self) -> Result<Element, Refusal> {
        self.at = self.text.len() - self.text.trim_start_matches('\u{feff}').len();
        if self.rest().starts_with("<?xml ") {
            self.behind("?>", "The first line")?;
        }
        self.idle()?;
        if self.rest().starts_with("<!DOCTYPE") {
            let own = self.rest().split('>').next().unwrap_or_default();
            if own.contains('[') {
                return self.refuse(self.at, "The DOCTYPE defines words of its own, which can stand for anything. Export the file without them.");
            }
            self.behind(">", "The DOCTYPE")?;
        }
        self.idle()?;
        let start = self.at;
        let root = self.element(0)?;
        let space = root.as_ref().and_then(|root| root.get("xmlns"));
        if space != Some("http://www.w3.org/2000/svg") {
            return self.refuse(start, "The file does not begin with a svg element. It has to be a drawing with xmlns=\"http://www.w3.org/2000/svg\".");
        }
        self.idle()?;
        match self.rest().is_empty() {
            true => Ok(root.expect("the first element")),
            false => self.refuse(self.at, "Something stands behind the drawing. Take it out."),
        }
    }

    fn name(&mut self) -> String {
        let own = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.');
        let end = self.rest().find(|c| !own(c)).unwrap_or(self.rest().len());
        let name = self.rest()[..end].to_owned();
        self.at += end;
        name
    }

    /// The element that begins here, or nothing if it only says something about the drawing.
    fn element(&mut self, depth: usize) -> Result<Option<Element>, Refusal> {
        let at = self.at;
        if depth > DEPTH {
            return self.refuse(at, format!("The elements stand more than {DEPTH} deep. Export the drawing with fewer groups."));
        }
        if !self.rest().starts_with('<') {
            return self.refuse(at, "The Kit expects an element here.");
        }
        self.at += 1;
        let name = self.name();
        if SAID.contains(&name.as_str()) {
            let head = self.rest().split_inclusive('>').next().unwrap_or_default();
            if head.ends_with("/>") {
                self.at += head.len();
                return Ok(None);
            }
            self.behind(&format!("</{name}>"), &format!("The element {name}"))?;
            return Ok(None);
        }
        let style = name == "style";
        if !(if depth == 0 { name == "svg" } else { style || listed(ELEMENTS, &name) }) {
            if depth == 0 {
                return self.refuse(at, "The file does not begin with a svg element. It has to be a drawing with xmlns=\"http://www.w3.org/2000/svg\".");
            }
            return self.refuse(at, format!("The drawing has the element {name}. {}", known(&name)));
        }
        let mut element = Element { name, at, attributes: Vec::new(), children: Vec::new() };
        loop {
            let before = self.at;
            self.space();
            if self.rest().starts_with("/>") {
                self.at += 2;
                return Ok((!style).then_some(element));
            }
            if self.rest().starts_with('>') {
                self.at += 1;
                break;
            }
            let (place, name) = (self.at, self.name());
            let quote = self.rest().strip_prefix('=').and_then(|rest| rest.chars().next()).filter(|c| matches!(c, '"' | '\''));
            let (Some(quote), false) = (quote, name.is_empty() || place == before) else {
                return self.refuse(place, "The Kit expects an attribute here, as width=\"4\".");
            };
            self.at += 2;
            let start = self.at;
            self.behind(&quote.to_string(), &format!("The attribute {name}"))?;
            let value = plain(&self.text[start..self.at - 1]).map_err(|why| (place, why))?;
            if element.get(&name).is_some() {
                return self.refuse(place, format!("The attribute {name} stands twice here. Take one out."));
            }
            element.attributes.push((name, value));
        }
        let end = format!("</{}", element.name);
        if style {
            // Turning a conditional rule into an attribute would apply it on every medium.
            if element.get("media").is_some_and(|media| !media.trim().is_empty() && !media.trim().eq_ignore_ascii_case("all")) {
                return self.refuse(at, "A style of the drawing has a media condition. Move the rule with its condition to the stylesheet of the page, or write html.img for this file.");
            }
            if element.get("type").is_some_and(|kind| !kind.trim().is_empty() && !kind.trim().eq_ignore_ascii_case("text/css")) {
                return self.refuse(at, "A style of the drawing has a type other than text/css. Take it out, or export the drawing with CSS.");
            }
            let start = self.at;
            self.behind(&end, "The style element")?;
            let text = &self.text[start..self.at - end.len()];
            self.styles.push((at, text.replace("<![CDATA[", "").replace("]]>", "")));
        }
        while !style {
            self.idle()?;
            if self.rest().starts_with(&end) {
                self.at += end.len();
                break;
            }
            if self.rest().starts_with("</") || self.rest().is_empty() {
                return self.refuse(self.at, format!("The element {} has no end.", element.name));
            }
            if !self.rest().starts_with('<') {
                return self.refuse(self.at, format!("The drawing has a text here. {}", known("text")));
            }
            element.children.extend(self.element(depth + 1)?);
        }
        self.space();
        if !self.rest().starts_with('>') {
            return self.refuse(self.at, format!("The element {} has no end.", element.name));
        }
        self.at += 1;
        Ok((!style).then_some(element))
    }
}

/// A value without the five references of XML and those by a number.
fn plain(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut pieces = text.split('&');
    out.push_str(pieces.next().unwrap_or_default());
    for piece in pieces {
        let (word, rest) = piece.split_once(';').unwrap_or((piece, ""));
        let number = word.strip_prefix('#').and_then(|own| match own.strip_prefix('x') {
            Some(own) => u32::from_str_radix(own, 16).ok(),
            None => own.parse().ok(),
        });
        out.push(match word {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => number.and_then(char::from_u32).ok_or("The Kit does not know what an & stands for here. Write the character itself.")?,
        });
        out.push_str(rest);
    }
    Ok(out)
}

/// What a style says, as `fill: red; stroke: none`.
fn says(text: &str) -> Result<Vec<(String, String)>, String> {
    let parts = text.split(';').map(str::trim).filter(|part| !part.is_empty());
    parts
        .map(|part| {
            let (name, value) = part.split_once(':').ok_or_else(|| format!("The Kit cannot read {part:?} in a style. A style is written as fill:red;stroke:none."))?;
            Ok((name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        })
        .collect()
}

/// The rules of a style element. Each is about elements by their name, their class or their id.
fn sheet(text: &str) -> Result<Vec<Rule>, String> {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    plain.push_str(rest);
    let mut all = Vec::new();
    let mut rest = plain.trim();
    while !rest.is_empty() {
        if rest.starts_with('@') {
            let word: String = rest.chars().take_while(|c| !c.is_whitespace() && *c != '{').take(30).collect();
            return Err(format!("The style of the drawing has {word}, which can load a file or move something. Take it out."));
        }
        let ((names, body), after) = rest.split_once('{').and_then(|(names, rest)| {
            let (body, after) = rest.split_once('}')?;
            Some(((names, body), after))
        }).ok_or("The style of the drawing has a rule without an end.")?;
        for name in names.split(',').map(str::trim) {
            let end = name.find(['.', '#']).unwrap_or(name.len());
            let word = |own: &str| !own.is_empty() && own.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            let mut marks = Vec::new();
            let mut left = &name[end..];
            while let Some(kind) = left.chars().next() {
                let own = &left[1..];
                let end = own.find(['.', '#']).unwrap_or(own.len());
                marks.push((kind, own[..end].to_owned()));
                left = &own[end..];
            }
            let tag = &name[..end];
            if !(tag.is_empty() && !marks.is_empty() || tag == "*" || word(tag)) || !marks.iter().all(|(_, own)| word(own)) {
                return Err(format!("The Kit cannot read the selector {name:?} in the style of the drawing. Write one class, id or element, as in .line{{stroke:red}}."));
            }
            all.push(Rule { tag: tag.to_owned(), marks, says: says(body)? });
        }
        rest = after.trim_start();
    }
    Ok(all)
}

/// An element with only what the page gets of it.
struct Made {
    name: String,
    at: usize,
    id: Option<String>,
    own: Vec<(String, String)>,
    children: Vec<Made>,
}

/// What a browser draws for one use of a part of the drawing.
#[derive(Clone, Default)]
struct Part {
    at: usize,
    /// Its own shapes, and one for the layer that a mask, a clip, a pattern or a filter is.
    shapes: usize,
    /// The other parts that it uses, and how many times.
    uses: BTreeMap<String, usize>,
}

impl Part {
    fn uses(&mut self, id: &str) {
        *self.uses.entry(id.to_owned()).or_default() += 1;
    }
}

impl Made {
    fn get(&self, name: &str) -> Option<&str> {
        self.own.iter().find(|(own, _)| own == name).map(|(_, value)| value.as_str())
    }

    /// The part of the drawing that this attribute names.
    fn link(&self, name: &str) -> Option<&str> {
        let value = self.get(name)?;
        let id = value.strip_prefix("url(").map_or(value, |own| own.split(')').next().unwrap_or_default());
        id.strip_prefix(&format!("#{}", own_id("")))
    }

    /// Adds what this element draws where it stands, and each part that has a name to `parts`. A
    /// shape has the fill and the stroke of what is around it, if it says none.
    fn count<'a>(&'a self, around: [Option<&'a str>; 2], here: &mut Part, parts: &mut BTreeMap<String, Part>) {
        let paint = |name: &str, at: usize| match self.get(name) {
            None | Some("inherit") => around[at],
            Some(_) => self.link(name),
        };
        let paints = [paint("fill", 0), paint("stroke", 1)];
        let layer = matches!(&*self.name, "mask" | "clipPath" | "pattern" | "filter");
        let shape = matches!(&*self.name, "path" | "circle" | "ellipse" | "rect" | "line" | "polyline" | "polygon");
        let mut own = Part { at: self.at, shapes: usize::from(layer || shape), uses: BTreeMap::new() };
        for id in ["mask", "clip-path", "filter", "href"].into_iter().filter_map(|name| self.link(name)) {
            own.uses(id);
        }
        if shape {
            paints.into_iter().flatten().for_each(|id| own.uses(id));
        }
        self.children.iter().for_each(|child| child.count(paints, &mut own, parts));
        if self.name == "filter" {
            own.shapes += self.steps();
        }
        if let Some(id) = &self.id {
            parts.insert(id.clone(), own.clone());
        }
        // These draw nothing where they stand.
        if !layer && !matches!(&*self.name, "defs" | "linearGradient" | "radialGradient") {
            here.shapes = here.shapes.saturating_add(own.shapes);
            for (id, count) in own.uses {
                *here.uses.entry(id).or_default() += count;
            }
        }
    }

    /// The steps of a filter. A step that takes the same one twice makes the browser do it twice.
    fn steps(&self) -> usize {
        let mut named = BTreeMap::new();
        let mut last = 0;
        for step in &self.children {
            let from = |own: &Made, name: &str| match own.get(name) {
                Some("SourceGraphic" | "SourceAlpha" | "BackgroundImage" | "BackgroundAlpha" | "FillPaint" | "StrokePaint") => 0,
                Some(name) => named.get(name).copied().unwrap_or(last),
                None => last,
            };
            let before = match &*step.name {
                "feFlood" | "feTurbulence" => 0,
                "feMerge" => step.children.iter().fold(0, |all: usize, one| all.saturating_add(from(one, "in"))),
                "feBlend" | "feComposite" | "feDisplacementMap" => from(step, "in").saturating_add(from(step, "in2")),
                _ => from(step, "in"),
            };
            last = before.saturating_add(1);
            if let Some(name) = step.get("result") {
                named.insert(name, last);
            }
        }
        last
    }
}

/// Refuses a drawing that a browser could not draw soon, or that uses a part inside itself.
fn bounded(drawing: &Part, parts: &BTreeMap<String, Part>) -> Result<(), Refusal> {
    let mut done = BTreeMap::<&str, usize>::new();
    for start in parts.keys() {
        if done.contains_key(start.as_str()) {
            continue;
        }
        let mut open = vec![(start.as_str(), parts[start].uses.keys())];
        while let Some((id, rest)) = open.last_mut() {
            let part = &parts[*id];
            if let Some(next) = rest.next() {
                if open.iter().any(|(own, _)| own == next) {
                    return Err((part.at, format!("The part {next:?} of the drawing uses itself, maybe by way of another one. Take one of these uses out.")));
                }
                if open.len() == DEPTH {
                    return Err((part.at, format!("The masks, clips, patterns and filters of the drawing use each other more than {DEPTH} deep. Export it with fewer of them inside each other.")));
                }
                if !done.contains_key(next.as_str()) {
                    open.push((next, parts[next].uses.keys()));
                }
                continue;
            }
            let all = part.uses.iter().fold(part.shapes, |all, (id, count)| all.saturating_add(count.saturating_mul(done[id.as_str()])));
            done.insert(id, all);
            open.pop();
        }
    }
    let of = |(id, count): (&String, &usize)| (count.saturating_mul(done[id.as_str()]), parts[id].at);
    let all = drawing.uses.iter().map(of).fold(0, |all: usize, (own, _)| all.saturating_add(own));
    match drawing.uses.iter().map(of).max() {
        Some((_, at)) if all > AGAIN => Err((at, format!("The masks, clips, patterns and filters of the drawing make a browser draw more than {AGAIN} parts, counted each time that one is used, and the page can stay empty meanwhile. Most of them come from this one. Export the drawing with fewer shapes in it, or use it for one group in place of each shape."))),
        _ => Ok(()),
    }
}

struct Writer {
    rules: Vec<Rule>,
    /// The ids of the drawing, and those that something points at.
    ids: BTreeSet<String>,
    used: BTreeSet<String>,
    found: Drawing,
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The name of a part in the page. No other part of any page has it.
fn own_id(id: &str) -> String {
    format!("aiv-draw-\0-{id}")
}

/// One side of the outer SVG. The other can be automatic, with the ratio of the viewBox.
fn dimension(text: &str) -> Option<&str> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("auto") {
        return Some(text);
    }
    let number = text.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let unit = text[number.len()..].to_ascii_lowercase();
    let value = number.parse::<f64>().ok()?;
    if !(0.0..10000.0).contains(&value) {
        return None;
    }
    match unit.as_str() {
        "" | "px" => Some(number),
        "%" | "em" | "ex" | "rem" | "ch" | "cm" | "mm" | "q" | "in" | "pt" | "pc"
        | "vw" | "vh" | "vmin" | "vmax" => Some(text),
        _ => None,
    }
}

impl Writer {
    fn ids(&mut self, element: &Element) -> Result<(), Refusal> {
        if let Some(id) = element.get("id")
            && !self.ids.insert(id.to_owned())
        {
            return Err((element.at, format!("Two elements of the drawing have the id {id:?}. Give each its own.")));
        }
        element.children.iter().try_for_each(|child| self.ids(child))
    }

    /// The id that an address of the drawing names. Any other address leaves the file.
    fn inner(&mut self, address: &str) -> Result<String, String> {
        let Some(id) = address.trim().strip_prefix('#') else {
            let short: String = address.chars().take(60).collect();
            return Err(format!("The drawing asks for {short:?}, and it can use nothing but its own parts. Put the pattern, the gradient or the filter into this file and name it as url(#name)."));
        };
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')) {
            return Err(format!("The id {id:?} has other signs than letters, digits, - and _. Give that part another id."));
        }
        if !self.ids.contains(id) {
            return Err(format!("The drawing uses its part {id:?} and has none with that id. Correct the name, or take the use out."));
        }
        self.used.insert(id.to_owned());
        Ok(own_id(id))
    }

    /// A value that can load nothing and escape from nothing.
    fn value(&mut self, name: &str, text: &str) -> Result<String, String> {
        let text = text.trim();
        let (start, rest) = match text.get(..4).filter(|own| POINTS.contains(&name) && own.eq_ignore_ascii_case("url(")) {
            None => (String::new(), text),
            Some(_) => {
                let (address, rest) = text[4..].split_once(')').ok_or_else(|| format!("The value of {name} has no end."))?;
                let address = address.trim().trim_matches(['"', '\'']);
                (format!("url(#{})", self.inner(address)?), rest)
            }
        };
        let sign = |c: char| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || "#.,+-%()/".contains(c);
        let refuse = || {
            let short: String = text.chars().take(60).collect();
            format!("{name} has the value {short:?} in the drawing. A value has numbers, words and colors, and url(#name) for another part of the drawing. Write it so, or take it out.")
        };
        if !rest.chars().all(sign) {
            return Err(refuse());
        }
        let mut before = rest.split('(');
        let last = before.next_back();
        for piece in before {
            let word = piece.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '-').next().unwrap_or_default();
            if !listed(FUNCTIONS, &word.to_ascii_lowercase()) {
                return Err(refuse());
            }
        }
        debug_assert!(last.is_some());
        Ok(start + rest)
    }

    /// The attributes of an element, with what the styles say about it among them.
    fn attributes(&mut self, element: &Element) -> Result<Vec<(String, String)>, Refusal> {
        let fail = |why: String| (element.at, why);
        let mut own: Vec<(String, String)> = Vec::new();
        let set = |own: &mut Vec<(String, String)>, name: &str, value: String| {
            own.retain(|(other, _)| other != name);
            own.push((name.to_owned(), value));
        };
        let mut styles = Vec::new();
        for rule in self.rules.iter().filter(|rule| rule.fits(element)) {
            styles.extend(rule.says.iter().cloned());
        }
        for (name, value) in &element.attributes {
            match name.as_str() {
                "id" | "class" => {}
                "style" => styles.extend(says(value).map_err(fail)?),
                "href" | "xlink:href" if matches!(&*element.name, "linearGradient" | "radialGradient" | "pattern") => {
                    let id = self.inner(value).map_err(fail)?;
                    // Check both addresses. Only a drawing without href uses the older one.
                    if name == "href" || element.get("href").is_none() {
                        set(&mut own, "href", format!("#{id}"));
                    }
                }
                "href" | "xlink:href" | "src" => {
                    return Err(fail(self.inner(value).err().unwrap_or_else(|| format!("The element {} has an address. Only a gradient and a pattern can name another part.", element.name))));
                }
                name if IDLE.contains(&name) || name == "xmlns" || name.starts_with("xmlns:") => {}
                name if name.get(..2).is_some_and(|on| on.eq_ignore_ascii_case("on")) => {
                    return Err(fail(format!("The element {} has {name}, which would run code in the page. Take it out.", element.name)));
                }
                name if listed(SHAPES, name) || listed(LOOKS, name) => {
                    let value = self.value(name, value).map_err(fail)?;
                    set(&mut own, name, value);
                }
                name => {
                    return Err(fail(format!("The element {} has the attribute {name}, which the Kit does not know. Take it out, or export the file as plain SVG.", element.name)));
                }
            }
        }
        // A style counts more than an attribute, and the style of the element more than a rule.
        let mut classes: BTreeMap<&str, String> = BTreeMap::new();
        for (name, value) in styles {
            if IDLE.contains(&name.as_str()) {
                continue;
            }
            if listed(LOOKS, &name) {
                let value = self.value(&name, &value).map_err(fail)?;
                set(&mut own, &name, value);
                continue;
            }
            let Some((name, all)) = RULES.iter().find(|(own, _)| *own == name) else {
                return Err(fail(format!("A style of the drawing has {name}, which the Kit does not know. Take it out, or export the file as plain SVG.")));
            };
            if !listed(all, &value) {
                return Err(fail(format!("A style of the drawing has {name}:{value}. {name} is one of these: {}.", all.replace(' ', ", "))));
            }
            classes.insert(name, value);
        }
        if !classes.is_empty() {
            let mut names = Vec::new();
            for (name, value) in classes {
                let class = format!("aiv-draw-{value}");
                self.found.rules.insert(class.clone(), format!("{name}: {value}"));
                names.push(class);
            }
            own.push(("class".into(), names.join(" ")));
        }
        Ok(own)
    }

    fn made(&mut self, element: Element) -> Result<Made, Refusal> {
        let own = self.attributes(&element)?;
        let id = element.get("id").map(str::to_owned);
        let children = element.children.into_iter().map(|child| self.made(child));
        Ok(Made { name: element.name, at: element.at, id, own, children: children.collect::<Result<_, _>>()? })
    }

    /// An id that nothing points at is only a name in the tool that drew it.
    fn write(&self, made: &Made, out: &mut String) {
        let id = made.id.as_ref().filter(|id| self.used.contains(*id));
        let id = id.map_or_else(String::new, |id| format!(" id=\"{}\"", own_id(id)));
        write!(out, "<{}{id}{}>", made.name, said(&made.own)).expect("a String");
        made.children.iter().for_each(|child| self.write(child, out));
        write!(out, "</{}>", made.name).expect("a String");
    }

    fn root(mut self, root: Element) -> Result<Drawing, Refusal> {
        root.children.iter().try_for_each(|child| self.ids(child))?;
        for name in ["width", "height"] {
            if let Some(value) = root.get(name) {
                let Some(length) = dimension(value) else {
                    return Err((root.at, format!("The Kit cannot read the {name} of the drawing. Write auto or a length from 0 to less than 10000, as 24, 1em or 100%.")));
                };
                write!(self.found.size, " {name}=\"{length}\"").expect("a String");
            }
        }
        // The page says these itself: the words come from Alt, and the place from the stylesheet.
        let ours = |name: &str| matches!(name, "role" | "x" | "y" | "width" | "height") || name.starts_with("aria-");
        let mut first = Element { name: root.name.clone(), at: root.at, attributes: Vec::new(), children: Vec::new() };
        first.attributes.extend(root.attributes.into_iter().filter(|(name, _)| !ours(name)));
        let mut own = self.attributes(&first)?;
        let grid = own.iter().find(|(name, _)| name == "viewBox");
        let grid = grid.map(|(_, value)| value.split([' ', ',', '\n', '\t']).filter(|n| !n.is_empty()).map(str::parse::<f64>).collect::<Vec<_>>());
        if !matches!(grid.as_deref(), Some([Ok(_), Ok(_), Ok(width), Ok(height)]) if *width > 0.0 && *height > 0.0) {
            return Err((root.at, "The svg element has no viewBox, so the drawing would not grow and shrink with its place. Give it one with the size of the drawing, as viewBox=\"0 0 48 36\".".into()));
        }
        if let Some(at) = own.iter().position(|(name, _)| name == "class") {
            self.found.class = own.remove(at).1;
        }
        self.found.own = said(&own);
        let children = root.children.into_iter().map(|child| self.made(child)).collect::<Result<_, _>>()?;
        let made = Made { name: root.name, at: root.at, id: None, own, children };
        let (mut whole, mut parts) = (Part::default(), BTreeMap::new());
        made.count([None; 2], &mut whole, &mut parts);
        bounded(&whole, &parts)?;
        let mut inside = String::new();
        made.children.iter().for_each(|one| self.write(one, &mut inside));
        self.found.inside = inside;
        Ok(self.found)
    }
}

/// These attributes as they stand in a tag.
fn said(own: &[(String, String)]) -> String {
    own.iter().map(|(name, value)| format!(" {name}=\"{}\"", escaped(value))).collect()
}

/// The stylesheet for all drawings of a site. It has one line for each value that some drawing uses,
/// so it stays small however many drawings there are.
pub(crate) fn stylesheet<'a>(all: impl Iterator<Item = &'a Drawing>) -> String {
    let rules: BTreeMap<_, _> = all.flat_map(|one| &one.rules).collect();
    rules.into_iter().fold(String::new(), |out, (class, says)| out + &format!(".{class} {{ {says} }}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(inside: &str) -> Result<Drawing, String> {
        let text = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 9 9\">{inside}</svg>");
        read(&text).map_err(|(_, why)| why)
    }

    #[test]
    fn a_drawing_keeps_its_shapes_and_gets_ids_of_its_own() {
        let text = "\u{feff}<?xml version=\"1.0\"?>\n<!-- by hand -->\n<svg class=\"art\" id=\"Layer_1\" version=\"1.1\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 36\" width=\"48px\" height=\"36\" role=\"img\" aria-labelledby=\"t\" style=\"isolation:isolate\" fill=\"none\">
  <title id=\"t\">A <b>boat</b></title><metadata><script>x()</script></metadata>
  <defs><linearGradient id=\"sea\"><stop offset=\"0\" stop-color=\"#fff\"/></linearGradient><linearGradient id=\"deep\" xlink:href=\"#sea\"/></defs>
  <path id=\"hull\" fill=\"url( '#deep' ) red\" d='M0 0h4\nz'/><g style=\"mix-blend-mode:multiply; stroke : rgb(0 0 0 / 50%)\" stroke=\"red\"><circle r=\"4\"/></g>
</svg>\n";
        let found = read(text).unwrap();
        assert_eq!(found.own, " viewBox=\"0 0 48 36\" fill=\"none\"");
        assert_eq!(found.size, " width=\"48\" height=\"36\"");
        assert_eq!(found.class, "aiv-draw-isolate");
        assert_eq!(found.inside, "<defs><linearGradient id=\"aiv-draw-\0-sea\"><stop offset=\"0\" stop-color=\"#fff\"></stop></linearGradient><linearGradient id=\"aiv-draw-\0-deep\" href=\"#aiv-draw-\0-sea\"></linearGradient></defs><path fill=\"url(#aiv-draw-\0-deep) red\" d=\"M0 0h4\nz\"></path><g stroke=\"rgb(0 0 0 / 50%)\" class=\"aiv-draw-multiply\"><circle r=\"4\"></circle></g>");
        assert_eq!(stylesheet([found.clone(), found].iter()), ".aiv-draw-isolate { isolation: isolate }\n.aiv-draw-multiply { mix-blend-mode: multiply }\n");
    }

    #[test]
    fn a_drawing_keeps_each_dimension_of_its_own() {
        let sized = |size: &str| {
            read(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" {size}/>"#))
        };
        for size in [
            r#"width="24""#, r#"height="16""#, r#"width="1em" height="1em""#,
            r#"width="100%" height="auto""#, r#"width="0" height="2.5rem""#,
        ] {
            let drawing = sized(size).unwrap();
            assert_eq!(drawing.size, format!(" {size}"));
            assert_eq!(drawing.own, r#" viewBox="0 0 24 24""#);
        }
        for width in ["-1", "10000", "3unknown", "NaN"] {
            let (_, why) = sized(&format!(r#"width="{width}""#)).unwrap_err();
            assert!(why.contains("cannot read the width"), "{width}: {why}");
        }
    }

    #[test]
    fn a_rule_for_paper_does_not_change_the_color_on_screen() {
        let color = |attr: &str| drawn(&format!(r#"<style {attr}>circle {{fill: black}}</style><circle fill="red"/>"#));
        for attr in [r#"media="print""#, r#"media="(min-width: 20em)""#] {
            assert!(color(attr).unwrap_err().contains("media condition"));
        }
        assert!(color(r#"type="text/plain""#).unwrap_err().contains("other than text/css"));
        for attr in [r#"media="all" type="text/css""#, r#"media="" "#] {
            assert_eq!(color(attr).unwrap().inside, r#"<circle fill="black"></circle>"#);
        }
    }

    #[test]
    fn href_wins_over_the_older_attribute_in_either_order() {
        for tag in ["linearGradient", "radialGradient", "pattern"] {
            let drawing = |attrs: &str| drawn(&format!(r#"<{tag} id="warm"/><{tag} id="cold"/><{tag} {attrs}/>"#));
            let first = drawing(r##"href="#warm" xlink:href="#cold""##).unwrap();
            let last = drawing(r##"xlink:href="#cold" href="#warm""##).unwrap();
            assert_eq!(first, last);
            assert!(first.inside.contains(" href=\"#aiv-draw-\0-warm\""));
            assert!(!first.inside.contains(" href=\"#aiv-draw-\0-cold\""));
            assert!(drawing(r##"xlink:href="#cold""##).unwrap().inside.contains(" href=\"#aiv-draw-\0-cold\""));
        }
    }

    /// A page loads no style that stands in it, so each rule becomes what the browser would make of it.
    #[test]
    fn the_styles_of_a_drawing_count_as_in_a_browser() {
        let style = "<style type=\"text/css\"><![CDATA[ /* x */ .a, #two { fill: red } path { fill: blue; opacity: .5 } .a.b{fill:url(#g)} ]]></style><clipPath id=\"g\"/>";
        let shapes = [
            ("<path/>", "<path fill=\"blue\" opacity=\".5\"></path>"),
            ("<path class=\"a\" fill=\"pink\"/>", "<path opacity=\".5\" fill=\"red\"></path>"),
            ("<path class=\"b a\"/>", "<path opacity=\".5\" fill=\"url(#aiv-draw-\0-g)\"></path>"),
            ("<path id=\"two\" class=\"a b\"/>", "<path opacity=\".5\" fill=\"red\"></path>"),
            ("<path id=\"two\" style=\"fill:green\"/>", "<path opacity=\".5\" fill=\"green\"></path>"),
            ("<circle class=\"a\"/>", "<circle fill=\"red\"></circle>"),
        ];
        for (shape, wanted) in shapes {
            let found = drawn(&format!("{style}{shape}")).unwrap().inside;
            assert!(found.ends_with(wanted), "{shape}: {found}");
        }
    }

    /// A mask that uses a mask is drawn again each time, so a short file can keep a browser busy for
    /// minutes. The page is empty meanwhile.
    #[test]
    fn a_drawing_that_a_browser_would_draw_without_end_is_refused() {
        // Each part has some shapes that use the next one.
        let nested = |tag: &str, by: &str, levels: usize, shapes: usize| {
            let part = |level: usize| {
                let next = if level < levels { format!(" {by}=\"url(#a{})\"", level + 1) } else { String::new() };
                format!("<{tag} id=\"a{level}\">{}</{tag}>", format!("<rect{next}/>").repeat(shapes))
            };
            (1..=levels).map(part).collect::<String>() + &format!("<path {by}=\"url(#a1)\"/>")
        };
        for (tag, by) in [("mask", "mask"), ("clipPath", "clip-path"), ("pattern", "fill"), ("pattern", "stroke")] {
            assert!(drawn(&nested(tag, by, 3, 10)).is_ok(), "{by}");
            assert!(drawn(&nested(tag, by, DEPTH, 1)).is_ok(), "{by}");
            for (inside, why) in [
                (nested(tag, by, 9, 10), "draw more than 10000 parts"),
                (nested(tag, by, 4, 10), "draw more than 10000 parts"),
                (nested(tag, by, DEPTH + 1, 1), "use each other more than 64 deep"),
                (format!("<{tag} id=\"a\"><rect {by}=\"url(#a)\"/></{tag}>"), "The part \"a\" of the drawing uses itself"),
                (format!("<{tag} id=\"a\"><rect {by}=\"url(#b)\"/></{tag}><{tag} id=\"b\"><g><rect {by}=\"url(#a)\"/></g></{tag}>"), "of the drawing uses itself"),
            ] {
                assert!(drawn(&inside).unwrap_err().contains(why), "{by} {why}");
            }
        }
        // A shape has the fill of its group, and a pattern the shapes of the one that it names.
        let group = |shapes: usize| format!("<pattern id=\"a\">{}</pattern><pattern id=\"b\" href=\"#a\"/><g fill=\"url(#b)\">{}</g>", "<rect fill=\"red\"/>".repeat(98), "<path/>".repeat(shapes));
        assert!(drawn(&group(100)).is_ok());
        assert!(drawn(&group(101)).is_err());
        // The steps of a filter, each with the one before it twice.
        let steps = |count: usize| {
            let own = |at: usize| format!("<feBlend in=\"s{at}\" in2=\"s{at}\" result=\"s{}\"/>", at + 1);
            format!("<filter id=\"a\"><feOffset result=\"s0\"/>{}</filter><path filter=\"url(#a)\"/>", (0..count).map(own).collect::<String>())
        };
        assert!(drawn(&steps(12)).is_ok());
        assert!(drawn(&steps(14)).is_err());
        // Shapes that stand there once are no reason, and neither are gradients.
        let many = "<linearGradient id=\"a\"><stop/></linearGradient>".to_owned() + &"<path fill=\"url(#a)\"/>".repeat(8000);
        assert!(drawn(&many).is_ok());
    }

    /// Each of these does something in a page, or nobody knows whether it does.
    #[test]
    fn whatever_is_on_no_list_is_refused_with_its_repair() {
        for (inside, why) in [
            ("<script>x()</script>", "the element script. It would run code in the page. Take it out."),
            ("<path onclick=\"x()\"/>", "has onclick, which would run code"),
            ("<path ONLOAD=\"x()\"/>", "has ONLOAD, which would run code"),
            ("<a href=\"https://other.example/\"><path/></a>", "the element a. It is a link"),
            ("<animate attributeName=\"href\" values=\"/x\"/>", "the element animate. It moves the drawing"),
            ("<set attributeName=\"href\" to=\"/x\"/>", "the element set. It moves the drawing"),
            ("<foreignObject><form/></foreignObject>", "the element foreignObject. It holds a part of a page"),
            ("<image href=\"/x.png\"/>", "the element image. It loads another file"),
            ("<filter><feImage href=\"/x.png\"/></filter>", "the element feImage. It loads another file"),
            ("<use href=\"#x\"/>", "the element use. It draws another part again"),
            ("<text>Boat</text>", "the element text. It is text in a font"),
            ("Boat", "a text here"),
            ("<svg/>", "a drawing inside the drawing"),
            ("<iframe/>", "the element iframe. The Kit does not know it"),
            ("<PATH/>", "the element PATH. The Kit does not know it"),
            ("<path data-x=\"1\"/>", "the attribute data-x, which the Kit does not know"),
            ("<path tabindex=\"0\"/>", "the attribute tabindex"),
            ("<path fill=\"url(https://other.example/x#y)\"/>", "The drawing asks for \"https://other.example/x#y\""),
            ("<path fill=\"url(/x.svg#y)\"/>", "The drawing asks for \"/x.svg#y\""),
            ("<path fill=\"url(#none)\"/>", "uses its part \"none\" and has none with that id"),
            ("<path mask=\"image-set('/x.png' 1x)\"/>", "mask has the value"),
            ("<path fill=\"red\" d=\"url(#x)\"/>", "d has the value"),
            ("<path fill=\"u\\72l(/x)\"/>", "fill has the value"),
            ("<path fill=\"red url(/x)\"/>", "fill has the value"),
            ("<path fill=\"var(--x)\"/>", "fill has the value"),
            ("<linearGradient href=\"/x.svg#y\"/>", "The drawing asks for \"/x.svg#y\""),
            ("<path href=\"#y\" id=\"y\"/>", "Only a gradient and a pattern can name another part"),
            ("<path style=\"position:fixed\"/>", "A style of the drawing has position"),
            ("<path style=\"background:url(/x)\"/>", "A style of the drawing has background"),
            ("<path style=\"fill:red!important\"/>", "fill has the value"),
            ("<path style=\"mix-blend-mode:url(x)\"/>", "mix-blend-mode is one of these: normal, multiply"),
            ("<style>@import '/x.css';</style>", "has @import, which can load a file or move something"),
            ("<style>@keyframes x{}</style>", "has @keyframes"),
            ("<style>g > path{fill:red}</style>", "cannot read the selector"),
            ("<style>path:hover{fill:red}</style>", "cannot read the selector"),
            ("<path id=\"a\"/><path id=\"a\"/>", "Two elements of the drawing have the id \"a\""),
            ("<path fill=\"&x;\"/>", "what an & stands for"),
            ("<path fill=\"url(#a&#1;b)\" id=\"a&#1;b\"/>", "has other signs than letters"),
            ("<path", "expects an attribute"),
            ("<g>", "has no end"),
        ] {
            let found = drawn(inside).unwrap_err();
            assert!(found.contains(why), "{inside}: {found}");
        }
        for (text, why) in [
            ("<!DOCTYPE svg [<!ENTITY x \"y\">]><svg/>", "The DOCTYPE defines words of its own"),
            ("<html/>", "does not begin with a svg element"),
            ("<svg viewBox=\"0 0 1 1\"/>", "does not begin with a svg element"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\"/>", "has no viewBox"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"/><script/>", "stands behind the drawing"),
            (&format!("<!--{}-->", " ".repeat(MOST)), "at most 256 KB"),
        ] {
            let (_, found) = read(text).unwrap_err();
            assert!(found.contains(why), "{text:.60}: {found}");
        }
        assert!(drawn(&"<g>".repeat(DEPTH + 1)).unwrap_err().contains("more than 64 deep"));
    }
}
