// A page as a value, and the HTML text of it. Only this module builds the parts of
// a page, and every part that it builds has a text.
//
// The parameter of Node says where a part may stand, and no value holds it. The compiler
// compares it, so a part never stands where the parser of a browser would close or move an
// element, and a control never stands outside a form.
import aiv/day.{type Day}

/// Text and the elements that stand beside it. `kind` is one of the next two types,
/// `caption` one of the three after them and `around` is Around.
pub opaque type Inside(kind, caption, around) {
  Inside
}

/// What stands around a part, however far: `press` is one of the four types after it and
/// `form` one of the two after those.
pub opaque type Around(press, form) {
  Around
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

/// The list of a cell. Only a cell can go over several columns or rows.
pub opaque type InCell {
  InCell
}

pub opaque type WithLinks {
  WithLinks
}

/// In a link nothing else can be pressed.
pub opaque type NoLinks {
  NoLinks
}

/// And neither in a button.
pub opaque type InButton {
  InButton
}

/// Nor in a summary, which opens and closes the rest.
pub opaque type InSummary {
  InSummary
}

pub opaque type InForm {
  InForm
}

pub opaque type NoForm {
  NoForm
}

/// The items of ul and ol.
pub opaque type InList(around) {
  InList
}

/// The dt and dd of a dl.
pub opaque type InTerms(around) {
  InTerms
}

/// The caption, thead, tbody and tfoot of a table.
pub opaque type InTable(around) {
  InTable
}

/// The rows of those three.
pub opaque type InRows(around) {
  InRows
}

/// The cells of a row.
pub opaque type InRow(around) {
  InRow
}

/// The part of a details that always shows.
pub opaque type InDetails {
  InDetails
}

/// Attributes alone, for an element that holds nothing.
pub opaque type NoContent {
  NoContent
}

/// The settings of a control.
pub opaque type InControl {
  InControl
}

type Anywhere

pub opaque type Node(place) {
  Text(String)
  Class(String)
  Id(String)
  Lang(String)
  /// What one element has and others have not, such as the size of an image: its name, and
  /// the attributes as they stand in the tag. No text of a program is in them.
  Own(String, String)
  Element(String, List(Node(Anywhere)))
  /// A tag, the name that a person hears for it, and its list.
  Labelled(String, String, List(Node(Anywhere)))
  Anchor(Url, List(Node(Anywhere)))
  Image(Url, Alt, List(Node(Anywhere)))
  Void(String)
  Form(Target, List(Node(Anywhere)))
  /// A whole form that only a button shows.
  Button(Target, List(Node(Anywhere)))
  /// The two forms for the host, with the words for a secret that it does not know.
  SignIn(String, List(Node(Anywhere)))
  SignOut(List(Node(Anywhere)))
  Submit(List(Node(Anywhere)))
  /// A button that fills the field with this name.
  Choose(String, Raw, List(Node(Anywhere)))
  /// The name of its field, the words that a person hears for it, the choices and the
  /// settings.
  Control(Control, String, String, List(Choice(Raw)), List(Node(Anywhere)))
  Hint(String)
  Autocomplete(String)
  Signed
  /// What the host says about an act, and whether it is an alert or a status.
  Said(role: String, text: String)
}

type Control {
  Line
  Area
  Whole
  Date
  Tick
  Select
  Radios
  Ticks
  Password
}

/// What a form asks: an act of the program, or one of its pages. The compiler makes it of
/// either one.
pub opaque type Target {
  /// The act itself, for whoever serves the page, its name and its fields.
  Ask(Raw, String, List(Entry))
  /// The path of the page, its name and the fields of its state.
  Search(String, String, List(Entry))
}

/// An act of the program. Only this can stand in a button.
pub type Asked

/// A field of what a form asks. Only the function of that form gets one, so no control can
/// stand without its form or name a field that does not exist.
pub type Field(value)

/// What somebody signs in with. Only one control takes it, and no act can hold it.
pub type Secret

/// A page of the program, to go to after an act.
pub type Goal

/// What a person gets after an act: the page, and what they read there if it changed
/// something.
pub opaque type Done {
  Done(to: Goal, text: String)
  Go(to: Goal)
}

/// One of the values that a person can choose, with its words.
pub opaque type Choice(value) {
  Choice(value: value, text: String)
}

/// Why the program refuses an act, in words that a person reads.
pub opaque type Refusal {
  Wrong(field: String, text: String)
  Refused(String)
}

/// What the Kit finds wrong before the program gets an act, and what nobody can know. The
/// program has the words for each.
pub type Trouble {
  Empty
  NoNumber
  NoDay
  NoChoice
  Stale
  SentBefore
  Unknown
}

/// A field with its name, how a text says its value, whether it needs one, whether a form
/// writes it that has no control for it, and its texts. It has none if somebody still has
/// to give them.
type Entry {
  Entry(name: String, kind: Kind, needed: Bool, kept: Bool, given: Result(List(String), Nil))
}

type Kind

/// Any value of the program.
type Raw

/// The body holds `before`, one main element with `main` in it, and `after`. No function
/// makes a main element, so a page has exactly one.
pub type Html {
  Html(
    lang: String,
    title: String,
    head: List(Head),
    before: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, NoForm)))),
    main: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, NoForm)))),
    after: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, NoForm)))),
  )
}

pub opaque type Head {
  Stylesheet(Url)
  Description(String)
  Icon(Url)
  Preview(Url, Alt)
}

pub type Alt {
  Alt(String)
  Decoration
}

pub opaque type Url {
  Url(String)
}

pub fn text(text: String) -> Node(Inside(kind, caption, around)) {
  Text(text)
}

pub fn class(names: String) -> Node(place) {
  Class(names)
}

pub fn id(name: String) -> Node(place) {
  Id(name)
}

pub fn lang(tag: String) -> Node(place) {
  Lang(tag)
}

pub fn a(
  href: Url,
  children: List(Node(Inside(kind, NoCaption, Around(NoLinks, form)))),
) -> Node(Inside(kind, caption, Around(WithLinks, form))) {
  Anchor(href, placed(children))
}

pub fn img(
  src: Url,
  alt: Alt,
  attributes: List(Node(NoContent)),
) -> Node(Inside(kind, caption, around)) {
  Image(src, alt, placed(attributes))
}

/// The width and the height. One without the other keeps no place free.
pub fn size(width: Int, height: Int) -> Node(NoContent) {
  case width > 0 && height > 0 {
    True -> Own("size", counted("width", width) <> counted("height", height))
    False -> Own("size", "")
  }
}

pub fn lazy() -> Node(NoContent) {
  Own("lazy", " loading=\"lazy\"")
}

pub fn br() -> Node(Inside(kind, caption, around)) {
  Void("br")
}

pub fn hr() -> Node(Inside(FlowContent, caption, around)) {
  Void("hr")
}

pub fn header(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("header", placed(children))
}

pub fn nav(
  label: String,
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Labelled("nav", label, placed(children))
}

pub fn section(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("section", placed(children))
}

pub fn article(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("article", placed(children))
}

pub fn aside(
  label: String,
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Labelled("aside", label, placed(children))
}

pub fn footer(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("footer", placed(children))
}

pub fn div(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("div", placed(children))
}

pub fn blockquote(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("blockquote", placed(children))
}

pub fn figure(
  children: List(Node(Inside(FlowContent, WithCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("figure", placed(children))
}

pub fn figcaption(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, WithCaption, around)) {
  Element("figcaption", placed(children))
}

/// A browser shows only the first summary as one, and writes a word of its own without any.
/// So there is exactly one, and nothing in it can be pressed.
pub fn details(
  summary: Node(InDetails),
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, form)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, form))) {
  Element("details", [same(summary), ..placed(children)])
}

pub fn summary(
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InSummary, form)))),
) -> Node(InDetails) {
  Element("summary", placed(children))
}

pub fn h1(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h1", placed(children))
}

pub fn h2(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h2", placed(children))
}

pub fn h3(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h3", placed(children))
}

pub fn h4(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h4", placed(children))
}

pub fn h5(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h5", placed(children))
}

pub fn h6(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("h6", placed(children))
}

pub fn p(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("p", placed(children))
}

pub fn pre(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("pre", placed(children))
}

pub fn span(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("span", placed(children))
}

pub fn strong(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("strong", placed(children))
}

pub fn em(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("em", placed(children))
}

pub fn small(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("small", placed(children))
}

pub fn mark(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("mark", placed(children))
}

pub fn cite(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("cite", placed(children))
}

pub fn q(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("q", placed(children))
}

pub fn code(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("code", placed(children))
}

pub fn kbd(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("kbd", placed(children))
}

pub fn time(
  day: Day,
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  let written = " datetime=\"" <> said(same(Day), same(day)) <> "\""
  Element("time", [Own("time", written), ..placed(children)])
}

pub fn sub(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("sub", placed(children))
}

pub fn sup(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(kind, caption, around)) {
  Element("sup", placed(children))
}

pub fn ul(
  children: List(Node(InList(around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("ul", placed(children))
}

pub fn ol(
  children: List(Node(InList(around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("ol", placed(children))
}

pub fn li(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(InList(around)) {
  Element("li", placed(children))
}

pub fn dl(
  children: List(Node(InTerms(around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("dl", placed(children))
}

pub fn dt(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(InTerms(around)) {
  Element("dt", placed(children))
}

pub fn dd(
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(InTerms(around)) {
  Element("dd", placed(children))
}

pub fn table(
  children: List(Node(InTable(around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("table", placed(children))
}

pub fn caption(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(InTable(around)) {
  Element("caption", placed(children))
}

pub fn thead(children: List(Node(InRows(around)))) -> Node(InTable(around)) {
  Element("thead", placed(children))
}

pub fn tbody(children: List(Node(InRows(around)))) -> Node(InTable(around)) {
  Element("tbody", placed(children))
}

pub fn tfoot(children: List(Node(InRows(around)))) -> Node(InTable(around)) {
  Element("tfoot", placed(children))
}

pub fn tr(children: List(Node(InRow(around)))) -> Node(InRows(around)) {
  Element("tr", placed(children))
}

pub fn th(
  children: List(Node(Inside(FlowContent, InCell, around))),
) -> Node(InRow(around)) {
  Element("th", placed(children))
}

pub fn td(
  children: List(Node(Inside(FlowContent, InCell, around))),
) -> Node(InRow(around)) {
  Element("td", placed(children))
}

pub fn colspan(columns: Int) -> Node(Inside(FlowContent, InCell, around)) {
  Own("colspan", several("colspan", columns))
}

pub fn rowspan(rows: Int) -> Node(Inside(FlowContent, InCell, around)) {
  Own("rowspan", several("rowspan", rows))
}

// Without it a cell takes one. For a browser 0 rows are all that follow.
fn several(name: String, count: Int) -> String {
  case count > 1 {
    True -> counted(name, count)
    False -> ""
  }
}

fn counted(name: String, count: Int) -> String {
  " " <> name <> "=\"" <> digits(count) <> "\""
}

/// The Kit gives `children` the fields of what the form asks. See `equations/forms.rs`.
pub fn form(
  asks: Target,
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, InForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, NoForm))) {
  Form(asks, placed(children))
}

pub fn button(
  asks: Asked,
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, NoForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, NoForm))) {
  Button(same(asks), placed(children))
}

pub fn submit(
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, InForm)))),
) -> Node(Inside(kind, caption, Around(WithLinks, InForm))) {
  Submit(placed(children))
}

pub fn choose(
  field: Field(value),
  value: value,
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, InForm)))),
) -> Node(Inside(kind, caption, Around(WithLinks, InForm))) {
  Choose(same(field), same(value), placed(children))
}

pub fn input(
  field: Field(String),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Line, same(field), label, [], placed(settings))
}

pub fn textarea(
  field: Field(String),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Area, same(field), label, [], placed(settings))
}

pub fn number(
  field: Field(Int),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Whole, same(field), label, [], placed(settings))
}

pub fn date(
  field: Field(Day),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Date, same(field), label, [], placed(settings))
}

pub fn checkbox(
  field: Field(Bool),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Tick, same(field), label, [], placed(settings))
}

pub fn select(
  field: Field(value),
  label: String,
  choices: List(Choice(value)),
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Select, same(field), label, same(choices), placed(settings))
}

pub fn radios(
  field: Field(value),
  label: String,
  choices: List(Choice(value)),
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Radios, same(field), label, same(choices), placed(settings))
}

pub fn checkboxes(
  field: Field(List(value)),
  label: String,
  choices: List(Choice(value)),
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Ticks, same(field), label, same(choices), placed(settings))
}

pub fn password(
  field: Field(Secret),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, InForm))) {
  Control(Password, same(field), label, [], placed(settings))
}

/// The Kit gives `children` the field for the secret.
pub fn sign_in(
  text: String,
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks, InForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, NoForm))) {
  SignIn(text, placed(children))
}

pub fn sign_out(
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, NoForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks, NoForm))) {
  SignOut(placed(children))
}

pub fn option(value: value, text: String) -> Choice(value) {
  Choice(value, text)
}

pub fn hint(text: String) -> Node(InControl) {
  Hint(text)
}

pub fn autocomplete(purpose: String) -> Node(InControl) {
  Autocomplete(purpose)
}

pub fn signed() -> Node(InControl) {
  Signed
}

pub fn done(to: Goal, text: String) -> Done {
  Done(to, text)
}

pub fn go(to: Goal) -> Done {
  Go(to)
}

pub fn wrong(field: String, text: String) -> Refusal {
  Wrong(field, text)
}

pub fn refused(text: String) -> Refusal {
  Refused(text)
}

pub fn stylesheet(href: Url) -> Head {
  Stylesheet(href)
}

pub fn description(text: String) -> Head {
  Description(text)
}

pub fn icon(href: Url) -> Head {
  Icon(href)
}

/// The image that a chat shows for a link to this page. The title and the description are
/// those of the page.
pub fn preview(image: Url, alt: Alt) -> Head {
  Preview(image, alt)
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

pub fn render(page: Html) -> String {
  document(page, [], [], Host(nothing, Error(Nil)))
}

fn nothing(
  _act: Raw,
  _fixed: List(#(String, String)),
  _open: List(String),
) -> List(#(String, String)) {
  []
}

/// The same for whoever serves the page. `offers` says whether this person may do an act, and
/// a form or a button of any other is left out. It also says who gets the two forms of a session. `adds` gives the hidden values that go with one,
/// from the act, the values that its form fixes and the names of the fields with a control.
/// `lost` has the words for an answer that never arrives, `refused` is the submission that this
/// page answers, and `said` has the words about an act that is done. Only
/// packages/core/pages.erl calls it.
@internal
pub fn answer(
  page: Html,
  offers: offers,
  adds: adds,
  lost: String,
  refused: refused,
  said: String,
) -> String {
  let own = fn(part) {
    case asks(placed(part), True) {
      True -> same(offered(placed(part), same(offers)))
      False -> part
    }
  }
  let page =
    Html(..page, before: own(page.before), main: own(page.main), after: own(page.after))
  let own = both(placed(page.before), both(placed(page.main), placed(page.after)))
  let refused = same(refused)
  let sender = found(refused, own)
  let first = case said, refused, sender {
    "", Ok(Submission(whole: "", wrong:, ..)), Error(_) -> [
      Said("alert", elsewhere(wrong, [])),
    ]
    "", Ok(Submission(whole:, ..)), Error(_) -> [Said("alert", whole)]
    "", _, _ -> []
    _, _, _ -> [Said("status", said)]
  }
  // Only the script needs these words, and no stylesheet shows what is in the head.
  let last = case blank(lost) || !asks(own, False) {
    True -> []
    False -> ["<meta name=\"aiv-unknown\" content=\"", escaped(lost), "\">"]
  }
  document(page, first, last, Host(same(adds), sender))
}

fn document(
  page: Html,
  first: List(Node(Anywhere)),
  last: List(String),
  host: Host,
) -> String {
  let main = Element("main", both(first, placed(page.main)))
  let body = both(placed(page.before), [main, ..placed(page.after)])
  join([
    "<!doctype html><html lang=\"",
    escaped(page.lang),
    "\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>",
    escaped(page.title),
    "</title>",
    ..heads(
      page.head,
      page,
      both(last, [
        "</head>",
        ..node(Element("body", body), Context("", "", Outside, host), ["</html>"])
      ])
    )
  ])
}

fn heads(head: List(Head), page: Html, rest: List(String)) -> List(String) {
  case head {
    [] -> rest
    [Stylesheet(Url(href)), ..more] -> [
      "<link rel=\"stylesheet\" href=\"",
      escaped(href),
      "\">",
      ..heads(more, page, rest)
    ]
    [Description(text), ..more] -> [
      "<meta name=\"description\" content=\"",
      escaped(text),
      "\">",
      ..heads(more, page, rest)
    ]
    [Icon(Url(href)), ..more] -> [
      "<link rel=\"icon\" href=\"",
      escaped(href),
      "\">",
      ..heads(more, page, rest)
    ]
    [Preview(Url("https://" <> _ as image), alt), ..more] -> {
      let words = case alt {
        Alt(text) -> text
        Decoration -> ""
      }
      let rest = graph("image:alt", words, heads(more, page, rest))
      let rest = graph("description", described(page.head), graph("image", image, rest))
      // X shows a large image only if the page asks for it.
      ["<meta name=\"twitter:card\" content=\"summary_large_image\">", ..graph("title", page.title, rest)]
    }
    // Another website reads it, and does not know what a shorter address begins with. The Kit
    // refuses one in the source, so this one comes from data.
    [Preview(_, _), ..more] -> heads(more, page, rest)
  }
}

/// A line of the Open Graph protocol, which chats and social networks read.
fn graph(name: String, text: String, rest: List(String)) -> List(String) {
  case blank(text) {
    True -> rest
    False -> ["<meta property=\"og:", name, "\" content=\"", escaped(text), "\">", ..rest]
  }
}

fn described(head: List(Head)) -> String {
  case head {
    [] -> ""
    [Description(text), ..] -> text
    [_, ..rest] -> described(rest)
  }
}

/// What only the host knows of a page: the hidden values that go with an act, and the
/// submission that the page answers.
type Host {
  Host(
    adds: fn(Raw, List(#(String, String)), List(String)) -> List(#(String, String)),
    refused: Result(Submission, Nil),
  )
}

/// A submission that was refused: the name of its act, the id of its form, all its texts,
/// what is wrong with a field, and what is wrong with the whole.
type Submission {
  Submission(
    act: String,
    form: String,
    texts: List(#(String, String)),
    wrong: List(Fault),
    whole: String,
    /// Whether only one form of the page can have sent it.
    only: Bool,
  )
}

/// The words for a field, those for a list to choose from, where nobody typed anything, and those
/// for a form that shows no such field.
type Fault {
  Fault(field: String, text: String, choice: String, otherwise: String)
}

type Context {
  /// `scope` is what a th in this part of a table names, and `id` the nearest id around it.
  Context(scope: String, id: String, form: Place, host: Host)
}

type Place {
  Outside
  /// The id of the form, its fields, what somebody typed, the words for each wrong field and
  /// the field that gets the focus.
  Within(
    id: String,
    entries: List(Entry),
    typed: Result(List(#(String, String)), Nil),
    wrong: List(Fault),
    focus: String,
  )
}

// Each function puts its strings before `rest`, so the text is joined once, at the end.
// A new part of a page has no text until node has a row for it. The compiler says so.
fn nodes(
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> node(child, context, nodes(more, context, rest))
  }
}

fn node(node: Node(Anywhere), context: Context, rest: List(String)) -> List(String) {
  case node {
    Text(text) -> [escaped(text), ..rest]
    // A parser drops one line break after this tag.
    Element("pre", children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</pre>", ..rest])
      ["<pre", ..attributes(own, ["\n", ..inside])]
    }
    // Without it a browser guesses from the cells around, and it can be wrong.
    Element("th", children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</th>", ..rest])
      let rest = attribute("scope", context.scope, attributes(own, inside))
      ["<th", ..special(children, "colspan", special(children, "rowspan", rest))]
    }
    Element("td", children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</td>", ..rest])
      let rest = attributes(own, inside)
      ["<td", ..special(children, "colspan", special(children, "rowspan", rest))]
    }
    Element("time", children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</time>", ..rest])
      ["<time", ..special(children, "time", attributes(own, inside))]
    }
    Element(tag, children) -> {
      let context = case tag {
        "thead" -> Context(..context, scope: "col")
        "tbody" | "tfoot" -> Context(..context, scope: "row")
        _ -> context
      }
      tagged(tag, children, context, rest)
    }
    Labelled(tag, label, children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</", tag, ">", ..rest])
      ["<", tag, ..words("aria-label", label, attributes(own, inside))]
    }
    Anchor(Url(href), children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, within(context, own), ["</a>", ..rest])
      ["<a", ..attribute("href", href, attributes(own, inside))]
    }
    Image(Url(src), alt, children) -> {
      let rest = attributes(shared(children, "", "", ""), rest)
      let rest = special(children, "size", special(children, "lazy", rest))
      let rest = case alt {
        Alt(text) -> words("alt", text, rest)
        Decoration -> [" alt=\"\"", ..rest]
      }
      ["<img", ..attribute("src", src, rest)]
    }
    Void(tag) -> ["<", tag, ">", ..rest]
    Form(asks, children) -> form_of(asks, children, True, context, rest)
    Button(asks, children) -> form_of(asks, [Submit(children)], False, context, rest)
    SignIn(text, children) -> sign(text, children, context, rest)
    SignOut(children) -> [
      "<form method=\"post\" action=\"/aiv/session/end\">",
      ..tagged("button", children, context, ["</form>", ..rest])
    ]
    Submit(children) -> tagged("button", children, context, rest)
    Choose(name, value, children) -> {
      let own = shared(children, "", "", "")
      let inside = nodes(children, context, ["</button>", ..rest])
      let text = case entry(context.form, name) {
        Ok(entry) -> said(entry.kind, value)
        Error(_) -> ""
      }
      ["<button", ..attribute("name", name, valued(text, attributes(own, inside)))]
    }
    Control(control, name, label, choices, settings) ->
      case context.form, entry(context.form, name) {
        Within(id, _, typed, wrong, focus), Ok(entry) -> {
          let form = #(id, typed, wrong, focus)
          shown(control, entry, label, choices, settings, form, rest)
        }
        _, _ -> rest
      }
    Said(role, text) -> told(role, text, rest)
    Class(_) | Id(_) | Lang(_) | Own(_, _) | Hint(_) | Autocomplete(_) | Signed -> rest
  }
}

fn tagged(
  tag: String,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let own = shared(children, "", "", "")
  let inside = nodes(children, within(context, own), ["</", tag, ">", ..rest])
  ["<", tag, ..attributes(own, inside)]
}

fn within(context: Context, own: #(String, String, String)) -> Context {
  case own {
    #(_, "", _) -> context
    #(_, id, _) -> Context(..context, id:)
  }
}

/// A form. It has no address if it asks an act, so a browser sends it to the page that
/// shows it, and the host knows which page to show again.
fn form_of(
  asks: Target,
  children: List(Node(Anywhere)),
  named: Bool,
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(class, _, lang) = shared(children, "", "", "")
  let #(id, fixed) = identity(asks, children, context.id)
  let own = case named {
    True -> #(class, id, lang)
    False -> #(class, "", lang)
  }
  let inside = fn(form, start) {
    let content = nodes(children, Context(..context, form:), ["</form>", ..rest])
    attributes(own, start(content))
  }
  case asks {
    Search(path, _, entries) -> [
      "<form",
      ..attribute(
        "action",
        path,
        inside(Within(id, entries, Error(Nil), [], ""), hiddens(fixed, _)),
      )
    ]
    Ask(act, name, entries) -> {
      let filled = filled(children, [])
      let #(form, whole) = case context.host.refused {
        Ok(own) if own.act == name && own.form == id ->
          case own.only || holds(own.texts, fixed) {
            True -> refilled(own, id, entries, filled)
            False -> #(Within(id, entries, Error(Nil), [], ""), "")
          }
        _ -> #(Within(id, entries, Error(Nil), [], ""), "")
      }
      let start = fn(content) {
        let values = both(context.host.adds(act, fixed, open(filled)), fixed)
        alert(whole, hidden("Act", name <> " " <> id, hiddens(values, content)))
      }
      ["<form method=\"post\"", ..inside(form, start)]
    }
  }
}

/// The two forms of a session, in the place of an act.
type Session {
  SignInForm
  SignOutForm
}

/// The form for the host. It takes one secret and never shows one again.
fn sign(
  text: String,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(class, own, lang) = shared(children, "", "", "")
  let id = case own {
    "" -> "sign-in"
    _ -> own
  }
  let whole = case context.host.refused {
    Ok(Submission(act: "", ..)) -> text
    _ -> ""
  }
  let entry = Entry(name: "token", kind: secret(), needed: True, kept: False, given: Ok([]))
  let form = Within(id, [entry], Error(Nil), [], "")
  let content = nodes(children, Context(..context, form:), ["</form>", ..rest])
  let values = context.host.adds(same(SignInForm), [], [])
  let start = attributes(#(class, id, lang), alert(whole, hiddens(values, content)))
  ["<form method=\"post\" action=\"/aiv/session\"", ..start]
}

/// The form of a submission that was refused, and the words for all of it. The focus goes
/// to these words, or to the first control that is wrong.
fn refilled(
  own: Submission,
  id: String,
  entries: List(Entry),
  filled: List(Filled),
) -> #(Place, String) {
  let whole = case own.whole {
    "" -> elsewhere(own.wrong, filled)
    text -> text
  }
  let focus = case whole {
    "" -> first(filled, own.wrong)
    _ -> ""
  }
  #(Within(id, entries, Ok(own.texts), own.wrong, focus), whole)
}

fn alert(text: String, rest: List(String)) -> List(String) {
  case text {
    "" -> rest
    _ -> told("alert", text, rest)
  }
}

fn told(role: String, text: String, rest: List(String)) -> List(String) {
  let rest = [" tabindex=\"-1\" autofocus=\"\">", escaped(text), "</p>", ..rest]
  ["<p", ..attribute("role", role, rest)]
}

/// The id of a form is the nearest one around it and the name of what it asks, so it stays
/// the same while a value of it changes. With it come the values that no control fills.
fn identity(
  asks: Target,
  children: List(Node(Anywhere)),
  around: String,
) -> #(String, List(#(String, String))) {
  let #(_, own, _) = shared(children, "", "", "")
  let #(name, entries) = case asks {
    Ask(_, name, entries) | Search(_, name, entries) -> #(name, entries)
  }
  let id = case own, around {
    "", "" -> name
    "", _ -> around <> "-" <> name
    _, _ -> own
  }
  #(id, fixed(entries, filled(children, [])))
}

fn fixed(entries: List(Entry), filled: List(Filled)) -> List(#(String, String)) {
  case entries {
    [] -> []
    [Entry(name:, kept:, given:, ..), ..rest] ->
      case kept && !fills(filled, name) {
        False -> fixed(rest, filled)
        True ->
          case given {
            Ok(texts) -> both(paired(name, texts), fixed(rest, filled))
            // Nothing fills it. The judge finds the empty value.
            Error(_) -> [#(name, ""), ..fixed(rest, filled)]
          }
      }
  }
}

fn paired(name: String, texts: List(String)) -> List(#(String, String)) {
  case texts {
    [] -> []
    [text, ..rest] -> [#(name, text), ..paired(name, rest)]
  }
}

/// A field that something in a form fills, and whether words can stand beside it.
type Filled {
  Filled(name: String, shows: Bool)
}

/// What fills a field in these parts, in the order of the page.
fn filled(children: List(Node(Anywhere)), rest: List(Filled)) -> List(Filled) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = filled(more, rest)
      case child {
        Control(_, name, _, _, _) -> [Filled(name, True), ..rest]
        Choose(name, _, _) -> [Filled(name, False), ..rest]
        Element(_, own) | Labelled(_, _, own) | Anchor(_, own) -> filled(own, rest)
        _ -> rest
      }
    }
  }
}

fn open(filled: List(Filled)) -> List(String) {
  case filled {
    [] -> []
    [one, ..rest] -> [one.name, ..open(rest)]
  }
}

fn fills(filled: List(Filled), name: String) -> Bool {
  case filled {
    [] -> False
    [one, ..rest] -> one.name == name || fills(rest, name)
  }
}

fn shows(filled: List(Filled), name: String) -> Bool {
  case filled {
    [] -> False
    [one, ..rest] -> one.name == name && one.shows || shows(rest, name)
  }
}

/// The first control in the page with something wrong.
fn first(filled: List(Filled), wrong: List(Fault)) -> String {
  case filled {
    [] -> ""
    [Filled(name, True), ..rest] ->
      case about(wrong, name) {
        "" -> first(rest, wrong)
        _ -> name
      }
    [_, ..rest] -> first(rest, wrong)
  }
}

/// The words for a field that the form does not show.
fn elsewhere(wrong: List(Fault), filled: List(Filled)) -> String {
  case wrong {
    [] -> ""
    [one, ..rest] ->
      case shows(filled, one.field) {
        True -> elsewhere(rest, filled)
        False -> one.otherwise
      }
  }
}

fn about(wrong: List(Fault), name: String) -> String {
  case wrong {
    [] -> ""
    [one, ..] if one.field == name -> one.text
    [_, ..rest] -> about(rest, name)
  }
}

fn chosen(wrong: List(Fault), name: String) -> String {
  case wrong {
    [] -> ""
    [one, ..] if one.field == name -> one.choice
    [_, ..rest] -> chosen(rest, name)
  }
}

fn entry(form: Place, name: String) -> Result(Entry, Nil) {
  case form {
    Outside -> Error(Nil)
    Within(entries: [], ..) -> Error(Nil)
    Within(entries: [one, ..], ..) if one.name == name -> Ok(one)
    Within(entries: [_, ..rest], ..) -> entry(Within(..form, entries: rest), name)
  }
}

/// The texts with this name.
fn texts(all: List(#(String, String)), name: String) -> List(String) {
  case all {
    [] -> []
    [#(own, text), ..rest] if own == name -> [text, ..texts(rest, name)]
    [_, ..rest] -> texts(rest, name)
  }
}

fn holds(all: List(#(String, String)), some: List(#(String, String))) -> Bool {
  case some {
    [] -> True
    [#(name, text), ..rest] -> has(texts(all, name), text) && holds(all, rest)
  }
}

fn has(all: List(String), text: String) -> Bool {
  case all {
    [] -> False
    [one, ..rest] -> one == text || has(rest, text)
  }
}

/// These parts without the forms and buttons of the acts that this person may not do.
fn offered(children: List(Node(Anywhere)), offers: fn(Raw) -> Bool) -> List(Node(Anywhere)) {
  case children {
    [] -> []
    [Form(Ask(act, ..), _) as own, ..rest] | [Button(Ask(act, ..), _) as own, ..rest] ->
      case offers(act) {
        True -> [own, ..offered(rest, offers)]
        False -> offered(rest, offers)
      }
    [SignIn(..) as own, ..rest] ->
      case offers(same(SignInForm)) {
        True -> [own, ..offered(rest, offers)]
        False -> offered(rest, offers)
      }
    [SignOut(_) as own, ..rest] ->
      case offers(same(SignOutForm)) {
        True -> [own, ..offered(rest, offers)]
        False -> offered(rest, offers)
      }
    [Element(tag, own), ..rest] -> [Element(tag, offered(own, offers)), ..offered(rest, offers)]
    [Labelled(tag, name, own), ..rest] -> [
      Labelled(tag, name, offered(own, offers)),
      ..offered(rest, offers)
    ]
    [own, ..rest] -> [own, ..offered(rest, offers)]
  }
}

/// Whether a part of these asks an act, or is a form of a session if those count too.
fn asks(children: List(Node(Anywhere)), session: Bool) -> Bool {
  case children {
    [] -> False
    [Form(Ask(..), _), ..] | [Button(_, _), ..] -> True
    [SignIn(..), ..] | [SignOut(_), ..] if session -> True
    [Element(_, own), ..rest] | [Labelled(_, _, own), ..rest] ->
      asks(own, session) || asks(rest, session)
    [_, ..rest] -> asks(rest, session)
  }
}

/// The submission, if it is certain which form of the page sent it. Of several forms with
/// one id it is the one whose fixed values are the same. A neighbour never gets the text.
fn found(
  refused: Result(Submission, Nil),
  page: List(Node(Anywhere)),
) -> Result(Submission, Nil) {
  case refused {
    Error(_) | Ok(Submission(act: "", ..)) -> refused
    Ok(own) ->
      case senders(page, "", own, []) {
        [_] -> Ok(Submission(..own, only: True))
        several ->
          case equals(several, own.texts) {
            [_] -> Ok(Submission(..own, only: False))
            _ -> Error(Nil)
          }
      }
  }
}

fn equals(
  all: List(List(#(String, String))),
  own: List(#(String, String)),
) -> List(List(#(String, String))) {
  case all {
    [] -> []
    [fixed, ..rest] ->
      case holds(own, fixed) {
        True -> [fixed, ..equals(rest, own)]
        False -> equals(rest, own)
      }
  }
}

/// The fixed values of each form that has the act and the id of the submission.
fn senders(
  children: List(Node(Anywhere)),
  around: String,
  own: Submission,
  rest: List(List(#(String, String))),
) -> List(List(#(String, String))) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = senders(more, around, own, rest)
      case child {
        Element(_, inside) | Labelled(_, _, inside) ->
          case shared(inside, "", "", "") {
            #(_, "", _) -> senders(inside, around, own, rest)
            #(_, id, _) -> senders(inside, id, own, rest)
          }
        Form(Ask(_, name, _) as asks, inside) if name == own.act ->
          sender(asks, inside, around, own, rest)
        Button(Ask(_, name, _) as asks, _) if name == own.act ->
          sender(asks, [], around, own, rest)
        _ -> rest
      }
    }
  }
}

fn sender(
  asks: Target,
  children: List(Node(Anywhere)),
  around: String,
  own: Submission,
  rest: List(List(#(String, String))),
) -> List(List(#(String, String))) {
  case identity(asks, children, around) {
    #(id, fixed) if id == own.form -> [fixed, ..rest]
    _ -> rest
  }
}

/// The settings of a control: its hint, its purpose, and whether a number can be negative.
fn settings(all: List(Node(Anywhere)), own: #(String, String, Bool)) -> #(String, String, Bool) {
  let #(hint, purpose, signed) = own
  case all {
    [] -> own
    [Hint(hint), ..rest] -> settings(rest, #(hint, purpose, signed))
    [Autocomplete(purpose), ..rest] -> settings(rest, #(hint, purpose, signed))
    [Signed, ..rest] -> settings(rest, #(hint, purpose, True))
    [_, ..rest] -> settings(rest, own)
  }
}

/// A control with its label, its hint and what is wrong with it. A stylesheet finds each by
/// its element: label or legend, small and strong.
fn shown(
  control: Control,
  entry: Entry,
  label: String,
  choices: List(Choice(Raw)),
  all: List(Node(Anywhere)),
  form: #(String, Result(List(#(String, String)), Nil), List(Fault), String),
  rest: List(String),
) -> List(String) {
  let #(id, typed, wrong, focus) = form
  let Entry(name:, kind:, needed:, given:, ..) = entry
  let id = id <> "-" <> name
  let own = shared(all, "", "", "")
  let #(hint, purpose, signed) = settings(all, #("", "", False))
  let fault = case control {
    Select -> chosen(wrong, name)
    _ -> about(wrong, name)
  }
  let given = case typed, given {
    Ok(all), _ -> texts(all, name)
    Error(_), Ok(texts) -> texts
    Error(_), Error(_) -> []
  }
  let notes = fn(rest) {
    noted("small", id <> "-hint", hint, noted("strong", id <> "-error", fault, rest))
  }
  let described = case hint, fault {
    "", "" -> ""
    _, "" -> id <> "-hint"
    "", _ -> id <> "-error"
    _, _ -> id <> "-hint " <> id <> "-error"
  }
  // What each control has, and what only one of them can have.
  let state = fn(rest) {
    let rest = flag("aria-invalid=\"true\"", fault != "", rest)
    let rest = attribute("aria-describedby", described, rest)
    flag("aria-required=\"true\"", needed, rest)
  }
  let focused = fn(rest) { flag("autofocus=\"\"", focus == name, rest) }
  let named = fn(rest) {
    attribute("id", id, attribute("name", name, state(focused(rest))))
  }
  let labelled = fn(rest) {
    ["<label for=\"", escaped(id), "\">", escaped(label), "</label>", ..rest]
  }
  let line = fn(kind, keyboard, rest) {
    let end = attribute("inputmode", keyboard, [">", ..rest])
    let end = valued(only(given), attribute("autocomplete", purpose, end))
    ["<input type=\"", kind, "\"", ..named(end)]
  }
  let wrapped = fn(rest) { ["<div", ..attributes(own, rest)] }
  let done = ["</div>", ..rest]
  case control {
    Line -> wrapped(labelled(notes(line(typed_as(purpose), "", done))))
    // An input of the type number throws away what is no number, and nobody could show it
    // again. The keys for digits have no minus on every phone.
    Whole if signed -> wrapped(labelled(notes(line("text", "", done))))
    Whole -> wrapped(labelled(notes(line("text", "numeric", done))))
    Date -> wrapped(labelled(notes(line("date", "", done))))
    // The browser keeps it for the person, and the page never has it.
    Password -> {
      let end = [" autocomplete=\"current-password\">", ..done]
      wrapped(labelled(notes(["<input type=\"password\"", ..named(end)])))
    }
    Area -> {
      // A parser drops one line break after this tag.
      let end = [">\n", escaped(only(given)), "</textarea>", ..done]
      let end = attribute("autocomplete", purpose, end)
      wrapped(labelled(notes(["<textarea", ..named(end)])))
    }
    Tick -> {
      let ticked = has(given, "true")
      let end = labelled(notes(done))
      let end = valued("true", flag("checked=\"\"", ticked, [">", ..end]))
      wrapped(hidden(name, "false", ["<input type=\"checkbox\"", ..named(end)]))
    }
    Select -> {
      let end = ["</select>", ..done]
      let options = options(choices, kind, given, end)
      // Without it a browser takes the first choice, and nobody sees that nobody chose it.
      let options = case needed && any(choices, kind, given) {
        True -> options
        False -> ["<option value=\"\"></option>", ..options]
      }
      let end = attribute("autocomplete", purpose, [">", ..options])
      wrapped(labelled(notes(["<select", ..named(end)])))
    }
    Radios | Ticks -> {
      let one = case control {
        Radios -> "radio"
        _ -> "checkbox"
      }
      let inputs = inputs(choices, one, name, kind, given, focus == name, ["</fieldset>", ..rest])
      let start = ["<legend>", escaped(label), "</legend>", ..notes(inputs)]
      // The script tells two groups apart by it.
      let own = case own {
        #(class, "", lang) -> #(class, id, lang)
        _ -> own
      }
      let role = case control {
        Radios -> [" role=\"radiogroup\""]
        _ -> []
      }
      // A group of boxes has no state of its own that a person could hear.
      let rest = case control {
        Radios -> state(attributes(own, start))
        _ -> attribute("aria-describedby", described, attributes(own, start))
      }
      ["<fieldset", ..both(role, rest)]
    }
  }
}

fn noted(tag: String, id: String, text: String, rest: List(String)) -> List(String) {
  case text {
    "" -> rest
    _ -> ["<", tag, " id=\"", escaped(id), "\">", escaped(text), "</", tag, ">", ..rest]
  }
}

/// The type of an input whose purpose has a keyboard and a check of its own.
fn typed_as(purpose: String) -> String {
  case purpose {
    "email" | "tel" | "url" -> purpose
    _ -> "text"
  }
}

fn only(texts: List(String)) -> String {
  case texts {
    [text, ..] -> text
    [] -> ""
  }
}

fn options(
  choices: List(Choice(Raw)),
  kind: Kind,
  given: List(String),
  rest: List(String),
) -> List(String) {
  case choices {
    [] -> rest
    [Choice(value, text), ..more] -> {
      let own = said(kind, value)
      let end = [">", escaped(text), "</option>", ..options(more, kind, given, rest)]
      ["<option", ..valued(own, flag("selected=\"\"", has(given, own), end))]
    }
  }
}

fn any(choices: List(Choice(Raw)), kind: Kind, given: List(String)) -> Bool {
  case choices {
    [] -> False
    [one, ..rest] -> has(given, said(kind, one.value)) || any(rest, kind, given)
  }
}

fn inputs(
  choices: List(Choice(Raw)),
  one: String,
  name: String,
  kind: Kind,
  given: List(String),
  focus: Bool,
  rest: List(String),
) -> List(String) {
  case choices {
    [] -> rest
    [Choice(value, text), ..more] -> {
      let own = said(kind, value)
      let rest = inputs(more, one, name, kind, given, False, rest)
      let end = ["> ", escaped(text), "</label></div>", ..rest]
      let end = flag("checked=\"\"", has(given, own), flag("autofocus=\"\"", focus, end))
      ["<div><label><input type=\"", one, "\"", ..attribute("name", name, valued(own, end))]
    }
  }
}

fn hiddens(values: List(#(String, String)), rest: List(String)) -> List(String) {
  case values {
    [] -> rest
    [#(name, text), ..more] -> hidden(name, text, hiddens(more, rest))
  }
}

// Without the last attribute a browser can put the values of another row back into them
// when somebody loads the page again.
fn hidden(name: String, text: String, rest: List(String)) -> List(String) {
  [
    "<input type=\"hidden\"",
    ..attribute("name", name, valued(text, [" autocomplete=\"off\">", ..rest]))
  ]
}

// An empty value is one too.
fn valued(text: String, rest: List(String)) -> List(String) {
  [" value=\"", escaped(text), "\"", ..rest]
}

fn flag(attribute: String, holds: Bool, rest: List(String)) -> List(String) {
  case holds {
    True -> [" ", attribute, ..rest]
    False -> rest
  }
}

fn attributes(own: #(String, String, String), rest: List(String)) -> List(String) {
  let #(class, id, lang) = own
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
  children: List(Node(Anywhere)),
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

// What only this element has under this name. Most cells have nothing, so nothing is written.
fn special(children: List(Node(Anywhere)), name: String, rest: List(String)) -> List(String) {
  case last(children, name, "") {
    "" -> rest
    written -> [written, ..rest]
  }
}

// Of several the last one counts.
fn last(children: List(Node(Anywhere)), name: String, written: String) -> String {
  case children {
    [] -> written
    [Own(own, written), ..rest] if own == name -> last(rest, name, written)
    [_, ..rest] -> last(rest, name, written)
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
fn placed(children: List(Node(place))) -> List(Node(Anywhere))

// The identity too, for what the compiler tells apart and a program does not.
@external(erlang, "aiv_json", "value")
fn same(value: a) -> b

@external(erlang, "aiv@pages", "secret")
fn secret() -> Kind

type Dated {
  Day
}

@external(erlang, "erlang", "integer_to_binary")
fn digits(number: Int) -> String

// The text that says a value of a field.
@external(erlang, "aiv@pages", "said")
fn said(kind: Kind, value: Raw) -> String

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
