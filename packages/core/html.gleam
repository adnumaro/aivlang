// A page as a value, and the HTML text of it. Only this module builds the parts of
// a page, and every part that it builds has a text.
//
// The first parameter of Node says where a part may stand, and no value holds it. The
// compiler compares it, so a part never stands where the parser of a browser would
// close or move an element. The second one is the application's type of acts. No part
// uses it yet.

/// Text and the elements that stand beside it. `kind` is one of the next two types,
/// `caption` one of the two after them and `links` one of the last two.
pub opaque type Inside(kind, caption, links) {
  Inside
}

pub opaque type FlowContent {
  FlowContent
}

pub opaque type PhrasingContent {
  PhrasingContent
}

/// The list of a figure. Only there a figcaption belongs to something.
pub opaque type WithCaption {
  WithCaption
}

pub opaque type NoCaption {
  NoCaption
}

pub opaque type WithLinks {
  WithLinks
}

pub opaque type NoLinks {
  NoLinks
}

/// The items of ul and ol.
pub opaque type InList(links) {
  InList
}

/// The dt and dd of a dl.
pub opaque type InTerms(links) {
  InTerms
}

/// The caption, thead, tbody and tfoot of a table.
pub opaque type InTable(links) {
  InTable
}

/// The rows of those three.
pub opaque type InRows(links) {
  InRows
}

/// The cells of a row.
pub opaque type InRow(links) {
  InRow
}

/// Attributes alone, for an element that holds nothing.
pub opaque type NoContent {
  NoContent
}

type Anywhere

pub opaque type Node(place, act) {
  Text(String)
  Class(String)
  Id(String)
  Lang(String)
  Element(String, List(Node(Anywhere, act)))
  /// A tag, the name that a person hears for it, and its list.
  Labelled(String, String, List(Node(Anywhere, act)))
  Anchor(Url, List(Node(Anywhere, act)))
  Image(Url, Alt, List(Node(Anywhere, act)))
  Void(String)
}

/// The body holds `before`, one main element with `main` in it, and `after`. No function
/// makes a main element, so a page has exactly one.
pub type Html(act) {
  Html(
    lang: String,
    title: String,
    head: List(Head),
    before: List(Node(Inside(FlowContent, NoCaption, WithLinks), act)),
    main: List(Node(Inside(FlowContent, NoCaption, WithLinks), act)),
    after: List(Node(Inside(FlowContent, NoCaption, WithLinks), act)),
  )
}

pub opaque type Head {
  Stylesheet(Url)
  Description(String)
}

pub type Alt {
  Alt(String)
  Decoration
}

pub opaque type Url {
  Url(String)
}

pub fn text(text: String) -> Node(Inside(kind, caption, links), act) {
  Text(text)
}

pub fn class(names: String) -> Node(place, act) {
  Class(names)
}

pub fn id(name: String) -> Node(place, act) {
  Id(name)
}

pub fn lang(tag: String) -> Node(place, act) {
  Lang(tag)
}

pub fn a(
  href: Url,
  children: List(Node(Inside(kind, NoCaption, NoLinks), act)),
) -> Node(Inside(kind, caption, WithLinks), act) {
  Anchor(href, placed(children))
}

pub fn img(
  src: Url,
  alt: Alt,
  attributes: List(Node(NoContent, act)),
) -> Node(Inside(kind, caption, links), act) {
  Image(src, alt, placed(attributes))
}

pub fn br() -> Node(Inside(kind, caption, links), act) {
  Void("br")
}

pub fn hr() -> Node(Inside(FlowContent, caption, links), act) {
  Void("hr")
}

pub fn header(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("header", placed(children))
}

pub fn nav(
  label: String,
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Labelled("nav", label, placed(children))
}

pub fn section(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("section", placed(children))
}

pub fn article(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("article", placed(children))
}

pub fn aside(
  label: String,
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Labelled("aside", label, placed(children))
}

pub fn footer(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("footer", placed(children))
}

pub fn div(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("div", placed(children))
}

pub fn blockquote(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("blockquote", placed(children))
}

pub fn figure(
  children: List(Node(Inside(FlowContent, WithCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("figure", placed(children))
}

pub fn figcaption(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, WithCaption, links), act) {
  Element("figcaption", placed(children))
}

pub fn h1(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h1", placed(children))
}

pub fn h2(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h2", placed(children))
}

pub fn h3(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h3", placed(children))
}

pub fn h4(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h4", placed(children))
}

pub fn h5(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h5", placed(children))
}

pub fn h6(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("h6", placed(children))
}

pub fn p(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("p", placed(children))
}

pub fn pre(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("pre", placed(children))
}

pub fn span(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("span", placed(children))
}

pub fn strong(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("strong", placed(children))
}

pub fn em(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("em", placed(children))
}

pub fn small(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("small", placed(children))
}

pub fn mark(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("mark", placed(children))
}

pub fn cite(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("cite", placed(children))
}

pub fn q(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("q", placed(children))
}

pub fn code(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("code", placed(children))
}

pub fn kbd(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("kbd", placed(children))
}

pub fn sub(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("sub", placed(children))
}

pub fn sup(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(Inside(kind, caption, links), act) {
  Element("sup", placed(children))
}

pub fn ul(
  children: List(Node(InList(links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("ul", placed(children))
}

pub fn ol(
  children: List(Node(InList(links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("ol", placed(children))
}

pub fn li(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(InList(links), act) {
  Element("li", placed(children))
}

pub fn dl(
  children: List(Node(InTerms(links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("dl", placed(children))
}

pub fn dt(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(InTerms(links), act) {
  Element("dt", placed(children))
}

pub fn dd(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(InTerms(links), act) {
  Element("dd", placed(children))
}

pub fn table(
  children: List(Node(InTable(links), act)),
) -> Node(Inside(FlowContent, caption, links), act) {
  Element("table", placed(children))
}

pub fn caption(
  children: List(Node(Inside(PhrasingContent, NoCaption, links), act)),
) -> Node(InTable(links), act) {
  Element("caption", placed(children))
}

pub fn thead(children: List(Node(InRows(links), act))) -> Node(InTable(links), act) {
  Element("thead", placed(children))
}

pub fn tbody(children: List(Node(InRows(links), act))) -> Node(InTable(links), act) {
  Element("tbody", placed(children))
}

pub fn tfoot(children: List(Node(InRows(links), act))) -> Node(InTable(links), act) {
  Element("tfoot", placed(children))
}

pub fn tr(children: List(Node(InRow(links), act))) -> Node(InRows(links), act) {
  Element("tr", placed(children))
}

pub fn th(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(InRow(links), act) {
  Element("th", placed(children))
}

pub fn td(
  children: List(Node(Inside(FlowContent, NoCaption, links), act)),
) -> Node(InRow(links), act) {
  Element("td", placed(children))
}

pub fn stylesheet(href: Url) -> Head {
  Stylesheet(href)
}

pub fn description(text: String) -> Head {
  Description(text)
}

/// The address of something in this site that is no page and that data names, such as an
/// uploaded picture. Each segment is data, stays one segment and leaves no folder.
pub fn path(segments: List(String)) -> Url {
  case segments {
    [] -> Url("/")
    _ -> Url(join(steps(segments)))
  }
}

fn steps(segments: List(String)) -> List(String) {
  case segments {
    [] -> []
    // A browser takes these out of a path, also if they are written with %.
    ["", ..rest] -> ["/~", ..steps(rest)]
    [".", ..rest] -> ["/~.", ..steps(rest)]
    ["..", ..rest] -> ["/~..", ..steps(rest)]
    [segment, ..rest] -> ["/", quoted(segment), ..steps(rest)]
  }
}

/// The place in this page with that id.
pub fn fragment(id: String) -> Url {
  Url("#" <> quoted(id))
}

/// The place with that id in another page.
pub fn at(page: Url, id: String) -> Url {
  let Url(address) = page
  case split(address, "#") {
    [address, ..] -> Url(address <> "#" <> quoted(id))
    [] -> page
  }
}

/// An address that comes as one String.
pub fn url(text: String) -> Result(Url, Nil) {
  case search(text, address, [Capture(None)]) {
    Match -> Ok(Url(text))
    Nomatch -> Error(Nil)
  }
}

const address = "(?i)\\A(?=https?://[a-z0-9._\\x80-\\xff-]+(:[0-9]+)?([/?#]|\\z)|mailto:.|tel:.|/(?!/)|#)[^\\x00-\\x20\\x7f\"<>\\\\^`{|}]+\\z"

pub fn render(page: Html(act)) -> String {
  let main = Element("main", placed(page.main))
  let body = both(placed(page.before), [main, ..placed(page.after)])
  join([
    "<!doctype html><html lang=\"",
    escaped(page.lang),
    "\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>",
    escaped(page.title),
    "</title>",
    ..heads(page.head, [
      "</head>",
      ..node(Element("body", body), "", ["</html>"])
    ])
  ])
}

fn heads(head: List(Head), rest: List(String)) -> List(String) {
  case head {
    [] -> rest
    [Stylesheet(Url(href)), ..more] -> [
      "<link rel=\"stylesheet\" href=\"",
      escaped(href),
      "\">",
      ..heads(more, rest)
    ]
    [Description(text), ..more] -> [
      "<meta name=\"description\" content=\"",
      escaped(text),
      "\">",
      ..heads(more, rest)
    ]
  }
}

// Each function puts its strings before `rest`, so the text is joined once, at the end.
// A new part of a page has no text until node has a row for it. The compiler says so.
// `scope` is what a th in this part of a table names.
fn nodes(
  children: List(Node(Anywhere, act)),
  scope: String,
  rest: List(String),
) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> node(child, scope, nodes(more, scope, rest))
  }
}

fn node(node: Node(Anywhere, act), scope: String, rest: List(String)) -> List(String) {
  case node {
    Text(text) -> [escaped(text), ..rest]
    // A parser drops one line break after this tag.
    Element("pre", children) -> [
      "<pre",
      ..attributes(children, ["\n", ..nodes(children, scope, ["</pre>", ..rest])])
    ]
    // Without it a browser guesses from the cells around, and it can be wrong.
    Element("th", children) -> [
      "<th",
      ..attribute(
        "scope",
        scope,
        attributes(children, nodes(children, scope, ["</th>", ..rest])),
      )
    ]
    Element(tag, children) -> {
      let scope = case tag {
        "thead" -> "col"
        "tbody" | "tfoot" -> "row"
        _ -> scope
      }
      ["<", tag, ..attributes(children, nodes(children, scope, ["</", tag, ">", ..rest]))]
    }
    Labelled(tag, label, children) -> [
      "<",
      tag,
      ..words(
        "aria-label",
        label,
        attributes(children, nodes(children, scope, ["</", tag, ">", ..rest])),
      )
    ]
    Anchor(Url(href), children) -> [
      "<a",
      ..attribute(
        "href",
        href,
        attributes(children, nodes(children, scope, ["</a>", ..rest])),
      )
    ]
    Image(Url(src), alt, children) -> {
      let rest = attributes(children, rest)
      let rest = case alt {
        Alt(text) -> words("alt", text, rest)
        Decoration -> [" alt=\"\"", ..rest]
      }
      ["<img", ..attribute("src", src, rest)]
    }
    Void(tag) -> ["<", tag, ">", ..rest]
    Class(_) | Id(_) | Lang(_) -> rest
  }
}

fn attributes(children: List(Node(Anywhere, act)), rest: List(String)) -> List(String) {
  let #(class, id, lang) = shared(children, "", "", "")
  attribute("class", class, attribute("id", id, attribute("lang", lang, [">", ..rest])))
}

fn attribute(name: String, value: String, rest: List(String)) -> List(String) {
  case value {
    "" -> rest
    _ -> [" ", name, "=\"", escaped(value), "\"", ..rest]
  }
}

// What a person hears. Without a word in it nothing is there, so that whoever checks the
// page finds the place. An empty alt would say that the image is only decoration.
fn words(name: String, value: String, rest: List(String)) -> List(String) {
  case blank(value) {
    True -> rest
    False -> attribute(name, value, rest)
  }
}

fn blank(text: String) -> Bool {
  case text {
    "" -> True
    " " <> rest | "\t" <> rest | "\n" <> rest | "\f" <> rest | "\r" <> rest -> blank(rest)
    _ -> False
  }
}

// Classes add up. Of several ids or languages the last one counts.
fn shared(
  children: List(Node(Anywhere, act)),
  class: String,
  id: String,
  lang: String,
) -> #(String, String, String) {
  case children {
    [] -> #(class, id, lang)
    [Class(""), ..rest] -> shared(rest, class, id, lang)
    [Class(more), ..rest] if class != "" -> shared(rest, class <> " " <> more, id, lang)
    [Class(class), ..rest] -> shared(rest, class, id, lang)
    [Id(id), ..rest] -> shared(rest, class, id, lang)
    [Lang(lang), ..rest] -> shared(rest, class, id, lang)
    [_, ..rest] -> shared(rest, class, id, lang)
  }
}

fn escaped(text: String) -> String {
  // Most strings are short and have nothing to escape, and replace costs far more.
  case plain(<<text:utf8>>) {
    True -> text
    False -> replace(text, ["&", "<", ">", "\"", "\r", "\u{0}"], reference, [Global])
  }
}

fn plain(bytes: BitArray) -> Bool {
  case bytes {
    <<"&":utf8, _:bytes>> | <<"<":utf8, _:bytes>> | <<">":utf8, _:bytes>> -> False
    <<"\"":utf8, _:bytes>> | <<"\r":utf8, _:bytes>> | <<0, _:bytes>> -> False
    <<_, rest:bytes>> -> plain(rest)
    _ -> True
  }
}

fn reference(character: String) -> String {
  case character {
    "&" -> "&amp;"
    "<" -> "&lt;"
    ">" -> "&gt;"
    "\"" -> "&quot;"
    // A parser reads a bare one as a line feed.
    "\r" -> "&#13;"
    // No HTML text can hold U+0000. A parser drops it or puts this in its place.
    _ -> "\u{FFFD}"
  }
}

fn quoted(text: String) -> String {
  join(octets(<<text:utf8>>))
}

fn octets(bytes: BitArray) -> List(BitArray) {
  case bytes {
    <<n, rest:bytes>>
      if n >= 97 && n <= 122 || n >= 65 && n <= 90 || n >= 48 && n <= 57 || n == 45 || n == 46 || n == 95 || n == 126
    -> [<<n>>, ..octets(rest)]
    <<high:size(4), low:size(4), rest:bytes>> -> [
      <<"%":utf8, digit(high), digit(low)>>,
      ..octets(rest)
    ]
    _ -> []
  }
}

fn digit(n: Int) -> Int {
  case n < 10 {
    True -> 48 + n
    False -> 55 + n
  }
}

// The identity. The compiler has compared the place by now.
@external(erlang, "aiv_json", "value")
fn placed(children: List(Node(place, act))) -> List(Node(Anywhere, act))

@external(erlang, "lists", "append")
fn both(first: List(a), second: List(a)) -> List(a)

@external(erlang, "erlang", "iolist_to_binary")
fn join(parts: List(part)) -> String

type Option {
  Global
  Capture(None)
}

type None {
  None
}

type Found {
  Match
  Nomatch
}

@external(erlang, "binary", "replace")
fn replace(
  text: String,
  found: List(String),
  with: fn(String) -> String,
  options: List(Option),
) -> String

@external(erlang, "binary", "split")
fn split(text: String, at: String) -> List(String)

@external(erlang, "re", "run")
fn search(text: String, pattern: String, options: List(Option)) -> Found
