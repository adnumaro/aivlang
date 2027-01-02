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

/// `box` is InBox or NoBox.
pub opaque type WithLinks(box) {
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

/// `group` is one of the next two types.
pub opaque type InForm(group) {
  InForm
}

/// What a group of choices holds, for a field of this type. Only there a choice fills one.
pub opaque type InChoices(value) {
  InChoices
}

pub opaque type NoChoices {
  NoChoices
}

pub opaque type NoForm {
  NoForm
}

/// Whether a popover or a dialog is around it, which a button in it can close.
pub opaque type InBox {
  InBox
}

pub opaque type NoBox {
  NoBox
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

/// The list of a details. Only a details can belong to a group of them.
pub opaque type InGroup {
  InGroup
}

/// The list of a link or a button. Only there another name takes the place of what shows, and
/// `mark` is one of the next three: what else can be said there.
pub opaque type WithName(mark) {
  WithName
}

/// A link can be the chosen one of several.
pub opaque type InLink {
  InLink
}

/// A button can be on, off or out of use.
pub opaque type InPress {
  InPress
}

/// One that only opens or closes something, or ends the session.
pub opaque type InOpener {
  InOpener
}

/// The shapes of a drawing.
pub opaque type InDrawing {
  InDrawing
}

/// The part of a details that always shows, and the button of a popover or a dialog.
pub opaque type InDetails {
  InDetails
}

/// The title of some fields, which stands before them.
pub opaque type InFieldset {
  InFieldset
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
  Looked(Dressed)
  Id(String)
  Lang(String)
  /// A value for the stylesheet: its name and its text.
  Data(String, String)
  /// What a person hears for a link or a button in place of what shows.
  Label(String)
  /// What one element has and others have not, such as the size of an image: its name, and
  /// the attributes as they stand in the tag.
  Own(String, String)
  Element(String, List(Node(Anywhere)))
  /// A tag, the name that a person hears for it, and its list.
  Labelled(String, String, List(Node(Anywhere)))
  Anchor(Url, List(Node(Anywhere)))
  Image(Url, Alt, List(Node(Anywhere)))
  /// The width and the height of its grid, its words and its shapes.
  Drawing(Int, Int, Alt, List(Node(Anywhere)))
  /// The whole text of a shape, or of an amount.
  Drawn(String)
  Void(String)
  Form(Target, List(Node(Anywhere)))
  /// A whole form that only a button shows.
  Button(Target, List(Node(Anywhere)))
  /// The two forms for the host, with the words for a secret that it does not know.
  SignIn(String, List(Node(Anywhere)))
  SignOut(List(Node(Anywhere)))
  Submit(List(Node(Anywhere)))
  /// The list of the button that opens it, and its own.
  Box(Box, List(Node(Anywhere)), List(Node(Anywhere)))
  /// A button that closes the nearest of them.
  Close(List(Node(Anywhere)))
  /// A button that fills the field with this name.
  Choose(String, Raw, List(Node(Anywhere)))
  /// The name of its field, the words that a person hears for it, the choices of a select and
  /// the settings, with the parts of a group behind them.
  Control(Control, String, String, List(Choice(Raw)), List(Node(Anywhere)))
  /// One of the values of the group around it, with its parts.
  Pick(Raw, List(Node(Anywhere)))
  /// A part that is about the field with this name.
  Beside(About, String, List(Node(Anywhere)))
  /// Where to show the message of the page or of the form around it.
  MessagePlace
  Hint(String)
  Placeholder(String)
  Autocomplete(String)
  Signed
  /// What the host says about an act, and whether it is an alert or a status.
  Said(role: String, text: String)
  /// A refused submission in front of the page that answers it, for a case.
  Refill(Submission)
}

/// What opens over the page.
type Box {
  Popover
  Dialog
}

/// The places of what the Kit says about a field, and what shows only for some fields.
type About {
  LabelFor
  HintFor
  ErrorFor
  Optional
  Required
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
  /// Nothing. The form stays in the browser. Its name and its fields.
  Stay(String, List(Entry))
}

/// What a form that stays in the browser has fields for. The Kit makes it of a value of the
/// program, and nobody gets the value back.
pub type Local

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
    before: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(NoBox), NoForm)))),
    main: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(NoBox), NoForm)))),
    after: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(NoBox), NoForm)))),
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

/// Only the Look named by the form of the site reaches this type.
pub opaque type Dressed {
  Dressed(String)
}

pub fn look(look: Dressed) -> Node(place) {
  Looked(look)
}

pub fn id(name: String) -> Node(place) {
  Id(name)
}

pub fn lang(tag: String) -> Node(place) {
  Lang(tag)
}

/// A stylesheet reads it with attr(data-part) or finds it with [data-part]. The Kit takes only
/// a name that stands in the source.
pub fn data(name: String, value: String) -> Node(place) {
  Data(name, value)
}

/// The words for a link or a button that shows a sign, or fewer words than a person needs who
/// hears it by itself.
pub fn label(words: String) -> Node(Inside(kind, WithName(mark), around)) {
  Label(words)
}

/// Whether this link is the chosen one of several.
pub fn current(on: Bool) -> Node(Inside(kind, WithName(InLink), around)) {
  Own("current", held(on, " aria-current=\"true\"", ""))
}

/// Whether what this button turns on is on.
pub fn pressed(on: Bool) -> Node(Inside(kind, WithName(InPress), around)) {
  Own("pressed", held(on, " aria-pressed=\"true\"", " aria-pressed=\"false\""))
}

/// Whether nobody can press this button now.
pub fn disabled(off: Bool) -> Node(Inside(kind, WithName(InPress), around)) {
  Own("disabled", held(off, " disabled=\"\"", ""))
}

fn held(holds: Bool, yes: String, no: String) -> String {
  case holds {
    True -> yes
    False -> no
  }
}

/// The heading with this id names the part around it, for a person who jumps from part to part.
pub fn named_by(id: String) -> Node(Inside(FlowContent, NoCaption, around)) {
  // Keep an empty id so the judge can report it.
  Own("named", " aria-labelledby=\"" <> escaped(id) <> "\"")
}

pub fn a(
  href: Url,
  children: List(Node(Inside(kind, WithName(InLink), Around(NoLinks, form)))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), form))) {
  Anchor(href, placed(children))
}

pub fn img(
  src: Url,
  alt: Alt,
  attributes: List(Node(NoContent)),
) -> Node(Inside(kind, caption, around)) {
  Image(src, alt, placed(attributes))
}

/// The drawing of a file in the page itself, so that it has the pixels of its design and the
/// stylesheet reaches its parts. The Kit reads the file and takes only what it knows.
pub fn inline(
  src: Url,
  alt: Alt,
  attributes: List(Node(NoContent)),
) -> Node(Inside(kind, caption, around)) {
  Image(src, alt, [Own("inline", " "), ..placed(attributes)])
}

/// A drawing in the page itself, on a grid that begins at 0 and 0. Its color and its lines
/// come from the stylesheet. Nothing in it has an address or a text.
pub fn svg(
  width: Int,
  height: Int,
  alt: Alt,
  shapes: List(Node(InDrawing)),
) -> Node(Inside(kind, caption, around)) {
  Drawing(width, height, alt, placed(shapes))
}

/// A path, in the notation of SVG. The Kit checks one that stands in the source, and one from
/// data with another character draws nothing.
pub fn shape(d: String) -> Node(InDrawing) {
  let d = case draws(<<d:utf8>>) {
    True -> d
    False -> ""
  }
  Drawn(join(["<path", ..attribute("d", d, ["></path>"])]))
}

/// Whether these are the characters of a path. The Kit has the same ones for the source, in
/// `pages/texts.rs`.
fn draws(path: BitArray) -> Bool {
  case path {
    <<>> -> True
    <<n, rest:bytes>> if n >= 48 && n <= 57 -> draws(rest)
    // A space, + , - and the full stop.
    <<n, rest:bytes>> if n == 32 || n >= 43 && n <= 46 -> draws(rest)
    <<n, rest:bytes>> ->
      case n {
        // A C E H L M Q S T V Z, in capitals and in small letters.
        65 | 67 | 69 | 72 | 76 | 77 | 81 | 83 | 84 | 86 | 90 -> draws(rest)
        97 | 99 | 101 | 104 | 108 | 109 | 113 | 115 | 116 | 118 | 122 -> draws(rest)
        _ -> False
      }
    _ -> False
  }
}

pub fn circle(x: Float, y: Float, radius: Float) -> Node(InDrawing) {
  let rest = measure("cx", x, measure("cy", y, measure("r", radius, ["></circle>"])))
  Drawn(join(["<circle", ..rest]))
}

pub fn rect(x: Float, y: Float, width: Float, height: Float) -> Node(InDrawing) {
  let rest = measure("width", width, measure("height", height, ["></rect>"]))
  Drawn(join(["<rect", ..measure("x", x, measure("y", y, rest))]))
}

/// Shapes with one look.
pub fn g(shapes: List(Node(InDrawing))) -> Node(InDrawing) {
  Element("g", placed(shapes))
}

fn measure(name: String, number: Float, rest: List(String)) -> List(String) {
  let whole = trunc(number)
  let text = case float(whole) == number {
    True -> digits(whole)
    False -> decimals(number, [Short])
  }
  [" ", name, "=\"", text, "\"", ..rest]
}

/// So much of a whole.
pub fn progress(about: String, value: Int, max: Int) -> Node(Inside(kind, caption, around)) {
  let max = at_least(max, 1)
  let value = case value > max {
    True -> max
    False -> at_least(value, 0)
  }
  let rest = [counted("value", value), counted("max", max), "></progress>"]
  Drawn(join(["<progress", ..words("aria-label", about, rest)]))
}

fn at_least(number: Int, least: Int) -> Int {
  case number < least {
    True -> least
    False -> number
  }
}

/// A text that a person hears when it changes, also while they are somewhere else. In a line,
/// a heading or a link it would be a part of other words.
pub fn output(
  children: List(Node(Inside(PhrasingContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Element("output", placed(children))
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

/// Parts that belong together, with the name that a person hears for them.
pub fn group(
  label: String,
  children: List(Node(Inside(FlowContent, NoCaption, around))),
) -> Node(Inside(FlowContent, caption, around)) {
  Labelled("group", label, placed(children))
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

/// A local choice outside a form. Its label cannot contain another control. No field, address
/// or submission has the state, so it is gone once the page loads again.
pub fn toggle(
  id: String,
  controls: String,
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(NoLinks, NoForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  let end = attribute("aria-controls", controls, ["> "])
  let input = Drawn(join(["<input type=\"checkbox\"", ..attribute("id", id, end)]))
  Element("label", [input, ..placed(children)])
}

/// A browser shows only the first summary as one, and writes a word of its own without any.
/// So there is exactly one, and nothing in it can be pressed.
pub fn details(
  summary: Node(InDetails),
  children: List(Node(Inside(FlowContent, InGroup, Around(WithLinks(box), form)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), form))) {
  Element("details", [same(summary), ..placed(children)])
}

/// Of all details with this name a browser keeps at most one open.
pub fn name(group: String) -> Node(Inside(FlowContent, InGroup, around)) {
  Own("name", join(attribute("name", group, [])))
}

/// A button, and what opens beside it when somebody presses it.
pub fn popover(
  summary: Node(InDetails),
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(InBox), form)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), form))) {
  Box(Popover, listed_in(summary), placed(children))
}

/// The same, and nothing else on the page can be pressed until it closes.
pub fn dialog(
  summary: Node(InDetails),
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(InBox), form)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), form))) {
  Box(Dialog, listed_in(summary), placed(children))
}

pub fn close(
  children: List(Node(Inside(PhrasingContent, WithName(InOpener), Around(InButton, form)))),
) -> Node(Inside(kind, caption, Around(WithLinks(InBox), form))) {
  Close(placed(children))
}

fn listed_in(summary: Node(InDetails)) -> List(Node(Anywhere)) {
  case same(summary) {
    Element(_, children) -> children
    _ -> []
  }
}

pub fn summary(
  children: List(Node(Inside(PhrasingContent, WithName(InOpener), Around(InSummary, form)))),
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
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(NoChoices))))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  Form(asks, placed(children))
}

/// A form that the browser keeps for itself. It has no address and asks nobody. The Kit gives
/// `children` the fields of a type of the program, as in `form`.
pub fn local_form(
  asks: Local,
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(NoChoices))))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  Form(same(asks), placed(children))
}

pub fn button(
  asks: Asked,
  children: List(Node(Inside(PhrasingContent, WithName(InPress), Around(InButton, NoForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  Button(same(asks), placed(children))
}

pub fn submit(
  children: List(Node(Inside(PhrasingContent, WithName(InPress), Around(InButton, InForm(group))))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Submit(placed(children))
}

/// A button that puts each field of a local form back as it was.
pub fn reset(
  children: List(Node(Inside(PhrasingContent, WithName(InPress), Around(InButton, InForm(group))))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Submit([Own("reset", " type=\"reset\""), ..placed(children)])
}

/// Fields that belong together, under a title that shows and that a person hears with them.
pub fn fieldset(
  legend: Node(InFieldset),
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(group))))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), InForm(group)))) {
  Element("fieldset", [same(legend), ..placed(children)])
}

pub fn legend(
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(NoLinks, NoForm)))),
) -> Node(InFieldset) {
  Element("legend", placed(children))
}

pub fn choose(
  field: Field(value),
  value: value,
  children: List(Node(Inside(PhrasingContent, WithName(InPress), Around(InButton, InForm(group))))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Choose(same(field), same(value), placed(children))
}

// A control is the element alone. Its label, its hint and what is wrong with it stand where the
// parts further down say, and the Kit ties them by the field. `aiv/ui` has a whole field in Aiv.
pub fn input(
  field: Field(String),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Line, same(field), label, [], placed(settings))
}

pub fn textarea(
  field: Field(String),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Area, same(field), label, [], placed(settings))
}

pub fn number(
  field: Field(Int),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Whole, same(field), label, [], placed(settings))
}

pub fn date(
  field: Field(Day),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Date, same(field), label, [], placed(settings))
}

pub fn checkbox(
  field: Field(Bool),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Tick, same(field), label, [], placed(settings))
}

pub fn select(
  field: Field(value),
  label: String,
  choices: List(Choice(value)),
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Select, same(field), label, same(choices), placed(settings))
}

pub fn radios(
  field: Field(value),
  label: String,
  parts: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(InChoices(value)))))),
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Radios, same(field), label, [], both(placed(settings), placed(parts)))
}

pub fn checkboxes(
  field: Field(List(value)),
  label: String,
  parts: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(InChoices(value)))))),
  settings: List(Node(InControl)),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Ticks, same(field), label, [], both(placed(settings), placed(parts)))
}

pub fn password(
  field: Field(Secret),
  label: String,
  settings: List(Node(InControl)),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Control(Password, same(field), label, [], placed(settings))
}

/// One of the values of a group, with what a person sees for it. The whole of it can be pressed.
pub fn choice(
  value: value,
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, InForm(NoChoices))))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(InChoices(value))))) {
  Pick(same(value), placed(children))
}

/// Where the label of a field stands, behind these parts.
pub fn label_for(
  field: Field(value),
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(InButton, InForm(NoChoices))))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Beside(LabelFor, same(field), placed(children))
}

/// Where the hint of a field stands, behind these parts. Without a hint there is nothing.
pub fn hint_for(
  field: Field(value),
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(WithLinks(box), NoForm)))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Beside(HintFor, same(field), placed(children))
}

/// The same for the words about what is wrong with a field. In a local form nobody answers, so
/// these parts are the words, and the stylesheet shows them when the field is wrong.
pub fn error_for(
  field: Field(value),
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(WithLinks(box), NoForm)))),
) -> Node(Inside(kind, caption, Around(WithLinks(box), InForm(group)))) {
  Beside(ErrorFor, same(field), placed(children))
}

/// Where the words about the whole form stand, if it comes back with any.
pub fn form_error() -> Node(Inside(FlowContent, caption, Around(WithLinks(box), InForm(group)))) {
  MessagePlace
}

/// Where the page reports success, or a refusal with no form left to show it.
pub fn page_message() -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  MessagePlace
}

/// Parts that show only if this field can stay empty.
/// A control cannot stand here because the field might hide it.
pub fn optional(
  field: Field(value),
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(press, NoForm)))),
) -> Node(Inside(kind, caption, Around(press, InForm(group)))) {
  Beside(Optional, same(field), placed(children))
}

/// Parts that show only if it cannot.
pub fn required(
  field: Field(value),
  children: List(Node(Inside(PhrasingContent, NoCaption, Around(press, NoForm)))),
) -> Node(Inside(kind, caption, Around(press, InForm(group)))) {
  Beside(Required, same(field), placed(children))
}

/// The Kit gives `children` the field for the secret.
pub fn sign_in(
  text: String,
  children: List(Node(Inside(FlowContent, NoCaption, Around(WithLinks(box), InForm(NoChoices))))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  SignIn(text, placed(children))
}

pub fn sign_out(
  children: List(Node(Inside(PhrasingContent, WithName(InOpener), Around(InButton, NoForm)))),
) -> Node(Inside(FlowContent, caption, Around(WithLinks(box), NoForm))) {
  SignOut(placed(children))
}

pub fn option(value: value, text: String) -> Choice(value) {
  Choice(value, text)
}

pub fn hint(text: String) -> Node(InControl) {
  Hint(text)
}

/// An example in a field that is empty. It is no label, and it goes once somebody types.
pub fn placeholder(text: String) -> Node(InControl) {
  Placeholder(text)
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
  case search(text, address, []) {
    Match(_) -> Ok(Url(text))
    Nomatch -> Error(Nil)
  }
}

const address = "(?i)\\A(?=https?://[a-z0-9._\\x80-\\xff-]+(:[0-9]+)?([/?#]|\\z)|mailto:.|tel:.|/(?!/)|#)[^\\x00-\\x20\\x7f\"<>\\\\^`{|}]+\\z"

pub fn render(page: Html) -> String {
  case placed(page.main) {
    // A page that `after_refused` gives.
    [Refill(own), ..main] -> {
      let #(first, sender) = refusal(Ok(own), page)
      document(Html(..page, main: same(main)), first, [], Host(nothing, sender))
    }
    // A case after success uses the same place as the service.
    [Said(..) as message, ..main] ->
      document(Html(..page, main: same(main)), [message], [], Host(nothing, Error(Nil)))
    _ -> document(page, [], [], Host(nothing, Error(Nil)))
  }
}

/// What a person hears who does not see the page, one part in each line.
pub fn heard(page: Html) -> String {
  case tree(render(page)) {
    Ok(page) -> written(page)
    // aiv/html reads each text that it writes. The tests of the Kit say so.
    Error(_) -> ""
  }
}

/// What a page has to say. `aivk judge` holds each one that a program has.
pub opaque type Case {
  Case(page: Html, lines: List(String))
}

pub fn expect(page: Html, lines: List(String)) -> Case {
  Case(page, lines)
}

/// The page that a person gets after an act.
pub fn after_done(page: Html, done: Done) -> Html {
  case done {
    Go(_) | Done(_, "") -> page
    Done(_, text) -> Html(..page, main: [same(Said("status", text)), ..page.main])
  }
}

/// The page with the form of an act that the program refused.
pub fn after_refused(page: Html, act: Asked, why: Refusal) -> Html {
  case same(act) {
    Search(..) | Stay(..) -> page
    Ask(_, name, entries) -> {
      let texts = filled_in(entries)
      let #(wrong, whole) = case why {
        Wrong(field, text) -> #([Fault(field, text, text, text)], "")
        Refused(text) -> #([], text)
      }
      let form = case equals(senders(parts_of(page), "", name, []), texts) {
        [#(id, _), ..] -> id
        [] -> ""
      }
      let own = Submission(act: name, form:, texts:, wrong:, whole:, only: False)
      Html(..page, main: [same(Refill(own)), ..page.main])
    }
  }
}

fn filled_in(entries: List(Entry)) -> List(#(String, String)) {
  case entries {
    [] -> []
    [Entry(name:, given: Ok(texts), ..), ..rest] ->
      both(paired(name, texts), filled_in(rest))
    [_, ..rest] -> filled_in(rest)
  }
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
  let #(first, sender) = refusal(same(refused), page)
  let first = case said {
    "" -> first
    _ -> [Said("status", said)]
  }
  // Only the script needs these words, and no stylesheet shows what is in the head.
  let last = case blank(lost) || !asks(parts_of(page), False) {
    True -> []
    False -> ["<meta name=\"aiv-unknown\" content=\"", escaped(lost), "\">"]
  }
  document(page, first, last, Host(same(adds), sender))
}

fn parts_of(page: Html) -> List(Node(Anywhere)) {
  both(placed(page.before), both(placed(page.main), placed(page.after)))
}

/// The submission for the form that sent it. If nobody knows which one did, the page
/// carries its words.
fn refusal(
  refused: Result(Submission, Nil),
  page: Html,
) -> #(List(Node(Anywhere)), Result(Submission, Nil)) {
  let sender = found(refused, parts_of(page))
  let first = case refused, sender {
    Ok(Submission(whole: "", wrong:, ..)), Error(_) -> [
      Said("alert", elsewhere(wrong, [])),
    ]
    Ok(Submission(whole:, ..)), Error(_) -> [Said("alert", whole)]
    _, _ -> []
  }
  #(first, sender)
}

fn document(
  page: Html,
  first: List(Node(Anywhere)),
  last: List(String),
  host: Host,
) -> String {
  let #(first, message) = case first {
    [] -> #([], [])
    _ -> message_at(first, parts_of(page))
  }
  let main = Element("main", both(first, placed(page.main)))
  let body = both(placed(page.before), [main, ..placed(page.after)])
  let text = numbered(join([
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
        ..node(Element("body", body), Context("", "", Outside, message, Error(Nil), Error(Nil), host), ["</html>"])
      ])
    )
  ]))
  case cut(text, ["<form method=\"dialog\""], []) {
    [_, _] -> local_document(text)
    _ -> text
  }
}

@external(erlang, "aiv@pages", "local_document")
fn local_document(text: String) -> String

/// The page with a number for each drawing of a file, in the place of the marks that it has in
/// its ids. So the same drawing can stand in a page twice. No other text holds a U+0000.
fn numbered(page: String) -> String {
  case cut(page, ["\u{0}\u{0}"], [Global]) {
    [first, _, ..] as pieces -> {
      let drawings = case pieces {
        [_, ..rest] -> each_numbered(rest, 1)
        [] -> []
      }
      case drawn_sheet(), cut(first, ["</title>"], []) {
        // It comes before the ones of the site, whose rules count more.
        Url(sheet), [start, rest] if sheet != "" ->
          join([start, "</title><link rel=\"stylesheet\" href=\"", escaped(sheet), "\">", rest, ..drawings])
        _, _ -> join([first, ..drawings])
      }
    }
    _ -> page
  }
}

fn each_numbered(pieces: List(String), number: Int) -> List(String) {
  case pieces {
    [] -> []
    [one, ..rest] -> [
      replace(one, ["\u{0}"], fn(_) { digits(number) }, [Global]),
      ..each_numbered(rest, number + 1)
    ]
  }
}

/// A drawing of a file: what its first tag has, its size and its class there, and what is in it.
/// The compiler lets no address stand here that is no such file.
@external(erlang, "aiv@pages", "drawing")
fn drawing(src: String) -> #(String, String, String, String)

/// The stylesheet with what no attribute of a drawing can say, or an empty address.
@external(erlang, "aiv@pages", "drawn_sheet")
fn drawn_sheet() -> Url

fn inlined(src: String, alt: Alt, children: List(Node(Anywhere)), rest: List(String)) -> List(String) {
  let #(own, size, class, inside) = drawing(src)
  let look = shared(both(children, [Class(class)]), "", "", "", [])
  let rest = attributes(look, [inside, "</svg>", ..rest])
  let size = case last(children, "size", "") {
    "" -> size
    given -> given
  }
  let rest = [size, own, ..special(children, "lazy", rest)]
  let rest = case alt {
    Alt(text) -> [" role=\"img\"", ..words("aria-label", text, rest)]
    Decoration -> [" aria-hidden=\"true\"", ..rest]
  }
  ["\u{0}\u{0}<svg", ..rest]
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
  /// `scope` is what a th in this part of a table names, `id` the nearest id around it and
  /// `box` the nearest popover or dialog with its id.
  Context(
    scope: String,
    id: String,
    form: Place,
    message: List(Node(Anywhere)),
    box: Result(#(Box, String), Nil),
    group: Result(Group, Nil),
    host: Host,
  )
}

/// The group around a choice: the type of its inputs, its field, how a text says a value of it,
/// and the values that are chosen.
type Group {
  Group(input: String, name: String, kind: Kind, given: List(String), needed: Bool)
}

/// What the Kit says about a field: its id, its label and its hint, whether several choices fill
/// it, and what the page has a place for.
type Fact {
  Fact(
    name: String,
    id: String,
    label: String,
    hint: String,
    control: Control,
    labelled: Bool,
    hinted: Bool,
    faulted: Bool,
  )
}

type Place {
  Outside
  /// The id of the form, its fields, what somebody typed, the words for each wrong field,
  /// the field that gets the focus, what the page shows of each, and whether the browser keeps
  /// the form for itself.
  Within(
    id: String,
    entries: List(Entry),
    typed: Result(List(#(String, String)), Nil),
    wrong: List(Fault),
    focus: String,
    facts: List(Fact),
    local: Bool,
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
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</pre>", ..rest])
      ["<pre", ..attributes(own, ["\n", ..inside])]
    }
    // Without it a browser guesses from the cells around, and it can be wrong.
    Element("th", children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</th>", ..rest])
      let rest = attribute("scope", context.scope, attributes(own, inside))
      ["<th", ..special(children, "colspan", special(children, "rowspan", rest))]
    }
    Element("td", children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</td>", ..rest])
      let rest = attributes(own, inside)
      ["<td", ..special(children, "colspan", special(children, "rowspan", rest))]
    }
    Element("time", children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</time>", ..rest])
      ["<time", ..special(children, "time", attributes(own, inside))]
    }
    Element("details", children) -> {
      let own = shared(children, "", "", "", [])
      let context = within(context, own)
      let inside = attributes(own, nodes(children, context, ["</details>", ..rest]))
      let inside = flag("open=\"\"", comes_back(children, context), inside)
      ["<details", ..special(children, "name", inside)]
    }
    Element("summary", children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</summary>", ..rest])
      ["<summary", ..said_as(children, attributes(own, inside))]
    }
    Element(tag, children) -> {
      let context = case tag {
        "thead" -> Context(..context, scope: "col")
        "tbody" | "tfoot" -> Context(..context, scope: "row")
        _ -> context
      }
      tagged(tag, children, context, rest)
    }
    Labelled("group", label, children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</section>", ..rest])
      let rest = special(children, "named", attributes(own, inside))
      ["<section role=\"group\"", ..words("aria-label", label, rest)]
    }
    Labelled(tag, label, children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</", tag, ">", ..rest])
      let rest = special(children, "named", attributes(own, inside))
      ["<", tag, ..words("aria-label", label, rest)]
    }
    Anchor(Url(href), children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, within(context, own), ["</a>", ..rest])
      let rest = special(children, "current", attributes(own, inside))
      ["<a", ..attribute("href", href, words("aria-label", label_of(children, ""), rest))]
    }
    Image(Url(src), alt, [Own("inline", _), ..children]) -> inlined(src, alt, children, rest)
    Image(Url(src), alt, children) -> {
      let rest = attributes(shared(children, "", "", "", []), rest)
      let rest = special(children, "size", special(children, "lazy", rest))
      let rest = case alt {
        Alt(text) -> words("alt", text, rest)
        Decoration -> [" alt=\"\"", ..rest]
      }
      ["<img", ..attribute("src", src, rest)]
    }
    Drawing(width, height, alt, shapes) -> {
      let inside = nodes(shapes, context, ["</svg>", ..rest])
      let rest = attributes(shared(shapes, "", "", "", []), inside)
      let rest = case alt {
        Alt(text) -> [" role=\"img\"", ..words("aria-label", text, rest)]
        Decoration -> [" aria-hidden=\"true\"", ..rest]
      }
      let #(width, height) = #(digits(width), digits(height))
      let grid = [" viewBox=\"0 0 ", width, " ", height, "\"", ..rest]
      ["<svg width=\"", width, "\" height=\"", height, "\"", ..grid]
    }
    Drawn(text) -> [text, ..rest]
    Void(tag) -> ["<", tag, ">", ..rest]
    Form(asks, children) -> form_of(asks, children, True, context, rest)
    // Nobody can ask the act now, so nothing of it is in the page.
    Button(asks, children) ->
      case off(children) {
        True -> ["<form method=\"post\">", ..button_of(children, context, ["</form>", ..rest])]
        False -> form_of(asks, [Submit(children)], False, context, rest)
      }
    SignIn(text, children) -> sign(text, children, context, rest)
    SignOut(children) -> [
      "<form method=\"post\" action=\"/aiv/session/end\">",
      ..button_of(children, context, ["</form>", ..rest])
    ]
    Submit(children) -> button_of(children, context, rest)
    Box(box, button, children) -> box_of(box, button, children, context, rest)
    Close(children) ->
      case context.box {
        Ok(#(box, id)) -> opener(children, ties(box, id, True, _), context, rest)
        // The compiler lets it stand nowhere else.
        Error(_) -> rest
      }
    Choose(name, value, children) -> {
      let own = shared(children, "", "", "", [])
      let inside = nodes(children, context, ["</button>", ..rest])
      let text = case entry(context.form, name) {
        Ok(entry) -> said(entry.kind, value)
        Error(_) -> ""
      }
      let rest = said_as(children, attributes(own, inside))
      ["<button", ..attribute("name", name, valued(text, rest))]
    }
    Control(control, name, _, choices, own) ->
      case context.form, entry(context.form, name) {
        Within(facts:, ..) as form, Ok(entry) ->
          case fact(facts, name) {
            Ok(fact) -> shown(control, entry, fact, choices, own, form, context, rest)
            Error(_) -> rest
          }
        _, _ -> rest
      }
    Pick(value, children) ->
      case context.group {
        Ok(Group(input:, name:, kind:, given:, needed:)) -> {
          let inside = nodes(children, Context(..context, group: Error(Nil)), ["</label>", ..rest])
          let text = said(kind, value)
          let end = flag("checked=\"\"", has(given, text), special(children, "focus", ["> ", ..inside]))
          let end = flag("required=\"\"", needed, end)
          let input = ["<input type=\"", input, "\"", ..attribute("name", name, valued(text, end))]
          ["<label", ..attributes(shared(children, "", "", "", []), input)]
        }
        // The compiler lets it stand nowhere else.
        Error(_) -> rest
      }
    Beside(about, name, children) -> at_its_place(about, name, children, context, rest)
    MessagePlace -> nodes(context.message, context, rest)
    Said(role, text) -> told(role, text, rest)
    Class(_) | Looked(_) | Id(_) | Lang(_) | Data(_, _) | Label(_) | Own(_, _) -> rest
    Hint(_) | Placeholder(_) | Autocomplete(_) | Signed | Refill(_) -> rest
  }
}

fn button_of(
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let own = shared(children, "", "", "", [])
  let inside = nodes(children, within(context, own), ["</button>", ..rest])
  ["<button", ..special(children, "reset", said_as(children, attributes(own, inside)))]
}

/// What a button says of itself beside what shows.
fn said_as(children: List(Node(Anywhere)), rest: List(String)) -> List(String) {
  let rest = special(children, "pressed", special(children, "disabled", rest))
  words("aria-label", label_of(children, ""), rest)
}

fn label_of(children: List(Node(Anywhere)), label: String) -> String {
  case children {
    [] -> label
    [Label(label), ..rest] -> label_of(rest, label)
    [_, ..rest] -> label_of(rest, label)
  }
}

fn off(children: List(Node(Anywhere))) -> Bool {
  last(children, "disabled", "") != ""
}

fn tagged(
  tag: String,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let own = shared(children, "", "", "", [])
  let inside = nodes(children, within(context, own), ["</", tag, ">", ..rest])
  ["<", tag, ..special(children, "named", attributes(own, inside))]
}

/// A button that sends nothing, also in a form.
fn opener(
  children: List(Node(Anywhere)),
  ties: fn(List(String)) -> List(String),
  context: Context,
  rest: List(String),
) -> List(String) {
  let inside = nodes(children, context, ["</button>", ..rest])
  let rest = said_as(children, attributes(shared(children, "", "", "", []), inside))
  ["<button type=\"button\"", ..ties(rest)]
}

/// What ties a button to a popover or a dialog. A browser that does not know `commandfor` goes
/// by `popovertarget` and opens the dialog as a popover. The others never read it.
fn ties(box: Box, id: String, closes: Bool, rest: List(String)) -> List(String) {
  let #(command, action) = case closes {
    True -> #(" command=\"close\"", [" popovertargetaction=\"hide\"", ..rest])
    False -> #(" command=\"show-modal\"", rest)
  }
  let rest = attribute("popovertarget", id, action)
  case box {
    Popover -> rest
    Dialog -> attribute("commandfor", id, [command, ..rest])
  }
}

/// A button and what it opens. The name is written out, because a dialog that is open makes
/// its button inert, and then the button gives none.
fn box_of(
  box: Box,
  button: List(Node(Anywhere)),
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(id, nearest) = box_id(box, button, children, context.id)
  let #(class, _, lang, data) = shared(children, "", "", "", [])
  let inner = Context(..context, id: nearest, box: Ok(#(box, id)))
  let #(start, end) = case box, comes_back(children, inner) {
    Popover, False -> #("<div popover=\"\" role=\"group\"", "</div>")
    // No attribute opens one, so it stands in the page until the next one comes.
    Popover, True -> #("<div role=\"group\"", "</div>")
    Dialog, False -> #("<dialog popover=\"\" closedby=\"any\"", "</dialog>")
    Dialog, True -> #("<dialog open=\"\" popover=\"\" closedby=\"any\"", "</dialog>")
  }
  let inside = attributes(#(class, id, lang, data), nodes(children, inner, [end, ..rest]))
  let label = label_of(button, "")
  let name = case blank(label) {
    True -> collapsed(join(line_of(button, [])))
    False -> label
  }
  let own = [start, ..words("aria-label", name, special(children, "named", inside))]
  opener(button, ties(box, id, False, _), context, own)
}

/// The words of a button in one line.
fn line_of(children: List(Node(Anywhere)), rest: List(String)) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = line_of(more, rest)
      case child {
        Text(text) -> [text, ..rest]
        Image(_, Alt(text), _) | Drawing(_, _, Alt(text), _) -> [" ", text, " ", ..rest]
        Void(_) -> [" ", ..rest]
        Element(_, own) -> line_of(own, rest)
        _ -> rest
      }
    }
  }
}

/// The id of a popover or a dialog, and the nearest one for the forms in it. Without one of
/// its own it says everything that somebody can do in it: what each form asks, with the values
/// that it fixes, such as the key of a record, and where each link leads. At its end stands a
/// number made of all that it shows and begins with. So two of them have one id only if they do
/// the same and say the same.
///
/// The number changes with a text, and somebody else can change that while a form is open. So
/// the forms get an id without it, by which the host finds them again with what a person typed,
/// and `bare` of the page script leaves it out too.
fn box_id(
  box: Box,
  button: List(Node(Anywhere)),
  children: List(Node(Anywhere)),
  around: String,
) -> #(String, String) {
  let #(_, own, _, _) = shared(children, "", "", "", [])
  case own {
    "" -> {
      let kind = case box {
        Popover -> "popover:"
        Dialog -> "dialog:"
      }
      // In another one of these, what it holds is enough to tell it from the others.
      let outer = case around {
        "popover:" <> _ | "dialog:" <> _ -> ""
        _ -> around
      }
      let does = join([kind, quoted(outer), ":", ..ended(asked(children, led(children, [])))])
      // It can be the same for two texts that somebody looks for, and then a button opens the
      // wrong text, and never another act or another address.
      let shows = displayed(button, [], Error(Nil), displayed(children, [], Error(Nil), []))
      let id = does <> digits(sum(<<join(shows):utf8>>, 7))
      case outer {
        "" -> #(id, does)
        _ -> #(id, outer)
      }
    }
    _ -> #(own, own)
  }
}

/// Each with the mark at its end that `quoted` leaves in no text.
fn ended(texts: List(String)) -> List(String) {
  case texts {
    [] -> []
    [text, ..rest] -> [text, ";", ..ended(rest)]
  }
}

/// What each form in these parts asks, in their order.
fn asked(children: List(Node(Anywhere)), rest: List(String)) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = asked(more, rest)
      case child {
        Element(_, own) | Labelled(_, _, own) | Box(_, _, own) -> asked(own, rest)
        Form(Ask(_, name, entries), own) -> [ask(name, entries, own), ..rest]
        Form(Search(path, _, entries), own) -> [ask(path, entries, own), ..rest]
        Form(Stay(name, entries), own) -> [ask(name, entries, own), ..rest]
        Button(Ask(_, name, entries), _) -> [ask(name, entries, []), ..rest]
        SignIn(_, _) -> ["sign-in", ..rest]
        SignOut(_) -> ["sign-out", ..rest]
        _ -> rest
      }
    }
  }
}

/// The name of an act or the path of a page, with the values that this form fixes and those of
/// its buttons.
fn ask(name: String, entries: List(Entry), children: List(Node(Anywhere))) -> String {
  let values = both(fixed(entries, filled(children), False), offers(children, entries, []))
  join([quoted(name), ..each_quoted(values)])
}

fn offers(
  children: List(Node(Anywhere)),
  entries: List(Entry),
  rest: List(#(String, String)),
) -> List(#(String, String)) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = offers(more, entries, rest)
      case child {
        Element(_, own) | Labelled(_, _, own) | Box(_, _, own) | Control(_, _, _, _, own) ->
          offers(own, entries, rest)
        Choose(name, value, _) ->
          case entry(Within("", entries, Error(Nil), [], "", [], False), name) {
            Ok(entry) -> [#(name, said(entry.kind, value)), ..rest]
            Error(_) -> rest
          }
        _ -> rest
      }
    }
  }
}

fn each_quoted(values: List(#(String, String))) -> List(String) {
  case values {
    [] -> []
    [#(name, text), ..rest] -> [":", quoted(name), "=", quoted(text), ..each_quoted(rest)]
  }
}

/// Where each link in these parts leads.
fn led(children: List(Node(Anywhere)), rest: List(String)) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = led(more, rest)
      case child {
        Element(_, own) | Labelled(_, _, own) | Box(_, _, own) | Form(_, own) -> led(own, rest)
        SignIn(_, own) | Control(_, _, _, _, own) | Beside(_, _, own) -> led(own, rest)
        Anchor(Url(href), _) -> ["@" <> quoted(href), ..rest]
        _ -> rest
      }
    }
  }
}

/// The remainder of these bytes as one number, which stays small enough to be quick.
fn sum(bytes: BitArray, so_far: Int) -> Int {
  case bytes {
    <<n, rest:bytes>> -> sum(rest, { so_far * 257 + n } % 562_949_953_421_231)
    _ -> so_far
  }
}

/// All that these parts show or begin with, each text behind the others. `entries` are the
/// fields of the form around them. A choice has the type of the group around it,
/// even if a design puts other parts between them.
fn displayed(
  children: List(Node(Anywhere)),
  entries: List(Entry),
  group: Result(Entry, Nil),
  rest: List(String),
) -> List(String) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = displayed(more, entries, group, rest)
      let show = fn(own) { displayed(own, entries, group, rest) }
      case child {
        Text(text) | Lang(text) | Label(text) | Own(_, text) | Drawn(text) | Void(text) ->
          behind([text], rest)
        Hint(text) | Placeholder(text) | Autocomplete(text) | Said(_, text) -> behind([text], rest)
        Data(name, text) -> behind([name, text], rest)
        Element(tag, own) -> behind([tag], show(own))
        Labelled(tag, label, own) -> behind([tag, label], show(own))
        Anchor(Url(href), own) -> behind([href], show(own))
        Image(Url(src), alt, own) -> behind([src, said_for(alt)], show(own))
        Drawing(width, height, alt, own) -> {
          let grid = [digits(width), digits(height), said_for(alt)]
          behind(grid, show(own))
        }
        Form(Ask(_, _, entries), own) | Form(Search(_, _, entries), own) | Form(Stay(_, entries), own) ->
          begun(entries, displayed(own, entries, Error(Nil), rest))
        Button(_, own) | SignOut(own) | Submit(own) | Close(own) | Choose(_, _, own) ->
          show(own)
        SignIn(text, own) -> behind([text], show(own))
        Box(_, button, own) -> displayed(button, entries, group, show(own))
        Control(_, name, label, choices, settings) -> {
          let field = entry(Within("", entries, Error(Nil), [], "", [], False), name)
          let rest = displayed(settings, entries, field, rest)
          behind([name, label], offered_by(choices, name, entries, rest))
        }
        // The judge adds a class, and its page has the same ids. The others show nothing.
        Class(_) | Looked(_) | Id(_) | Signed | Refill(_) | MessagePlace -> rest
        Beside(_, _, own) -> show(own)
        Pick(value, own) ->
          case group {
            Ok(field) -> behind([said(field.kind, value)], show(own))
            Error(_) -> show(own)
          }
      }
    }
  }
}

/// These texts with a mark behind each.
fn behind(texts: List(String), rest: List(String)) -> List(String) {
  case texts {
    [] -> rest
    [text, ..more] -> [text, "\u{0}", ..behind(more, rest)]
  }
}

fn said_for(alt: Alt) -> String {
  case alt {
    Alt(text) -> text
    Decoration -> ""
  }
}

/// What each field begins with.
fn begun(entries: List(Entry), rest: List(String)) -> List(String) {
  case entries {
    [] -> rest
    [Entry(name:, given: Ok(texts), ..), ..more] ->
      behind([name], behind(texts, begun(more, rest)))
    [_, ..more] -> begun(more, rest)
  }
}

fn offered_by(
  choices: List(Choice(Raw)),
  name: String,
  entries: List(Entry),
  rest: List(String),
) -> List(String) {
  case choices, entry(Within("", entries, Error(Nil), [], "", [], False), name) {
    [Choice(value, text), ..more], Ok(entry) ->
      behind([said(entry.kind, value), text], offered_by(more, name, entries, rest))
    _, _ -> rest
  }
}

/// Open these parts to show a message, a refused form or a field with something wrong.
fn comes_back(children: List(Node(Anywhere)), context: Context) -> Bool {
  let field = case context.form {
    Within(wrong: [_, ..] as wrong, ..) -> first(filled(children), wrong) != ""
    _ -> False
  }
  field
  || { context.message != [] && one_message_place(places_in(children, []), False) }
  || case context.host.refused {
    Error(_) -> False
    Ok(own) -> {
      let all = senders(children, context.id, own.act, [])
      case own.act, own.only {
        "", _ -> all != []
        _, True -> sent_by(own.form, all) != []
        _, False -> equals(sent_by(own.form, all), own.texts) != []
      }
    }
  }
}

fn within(context: Context, own: Look) -> Context {
  case own {
    #(_, "", _, _) -> context
    #(_, id, _, _) -> Context(..context, id:)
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
  let #(class, _, lang, data) = shared(children, "", "", "", [])
  let #(id, fixed) = identity(asks, children, context.id)
  let facts = facts(places_in(children, []), id)
  let own = case named {
    True -> #(class, id, lang, data)
    False -> #(class, "", lang, data)
  }
  let inside = fn(form, whole, start) {
    let content = form_content(children, form, whole, start, context, rest)
    special(children, "named", attributes(own, content))
  }
  case asks {
    Search(path, _, entries) -> [
      "<form",
      ..attribute(
        "action",
        path,
        inside(Within(id, entries, Error(Nil), [], "", facts, False), "", hiddens(fixed, _)),
      )
    ]
    // Nothing of it leaves the page, whoever submits it.
    Stay(_, entries) -> [
      "<form method=\"dialog\" autocomplete=\"off\"",
      ..inside(Within(id, entries, Error(Nil), [], "", facts, True), "", hiddens(fixed, _))
    ]
    Ask(act, name, entries) -> {
      let filled = shown_beside(filled(children), facts)
      let #(form, whole) = case context.host.refused {
        Ok(own) if own.act == name && own.form == id ->
          case own.only || holds(own.texts, fixed) {
            True -> refilled(own, id, entries, filled, facts)
            False -> #(Within(id, entries, Error(Nil), [], "", facts, False), "")
          }
        _ -> #(Within(id, entries, Error(Nil), [], "", facts, False), "")
      }
      let start = fn(content) {
        let values = both(context.host.adds(act, fixed, open(filled)), fixed)
        hidden("Act", name <> " " <> id, hiddens(values, content))
      }
      ["<form method=\"post\"", ..inside(form, whole, start)]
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
  let #(class, own, lang, data) = shared(children, "", "", "", [])
  let id = case own {
    "" -> "sign-in"
    _ -> own
  }
  let whole = case context.host.refused {
    Ok(Submission(act: "", ..)) -> text
    _ -> ""
  }
  let entry = Entry(name: "token", kind: secret(), needed: True, kept: False, given: Ok([]))
  let form = Within(id, [entry], Error(Nil), [], "", facts(places_in(children, []), id), False)
  let values = context.host.adds(same(SignInForm), [], [])
  let content = form_content(children, form, whole, hiddens(values, _), context, rest)
  let start = special(children, "named", attributes(#(class, id, lang, data), content))
  ["<form method=\"post\" action=\"/aiv/session\"", ..start]
}

/// Each form has its own message, independent of the page around it.
fn form_content(
  children: List(Node(Anywhere)),
  form: Place,
  whole: String,
  start: fn(List(String)) -> List(String),
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(first, message) = case whole {
    "" -> #([], [])
    _ -> message_at([Said("alert", whole)], children)
  }
  let content = nodes(children, Context(..context, form:, message:), ["</form>", ..rest])
  nodes(first, context, start(content))
}

/// The message gets the focus once. Without a single place for it, it stands first.
fn message_at(
  message: List(Node(Anywhere)),
  children: List(Node(Anywhere)),
) -> #(List(Node(Anywhere)), List(Node(Anywhere))) {
  case one_message_place(places_in(children, []), False) {
    True -> #([], message)
    False -> #(message, [])
  }
}

fn one_message_place(parts: List(Node(Anywhere)), seen: Bool) -> Bool {
  case parts {
    [] -> seen
    [MessagePlace, ..rest] -> !seen && one_message_place(rest, True)
    [_, ..rest] -> one_message_place(rest, seen)
  }
}

/// The form of a submission that was refused, and the words for all of it. The focus goes
/// to these words, or to the first control that is wrong.
fn refilled(
  own: Submission,
  id: String,
  entries: List(Entry),
  filled: List(Filled),
  facts: List(Fact),
) -> #(Place, String) {
  let whole = case own.whole {
    "" -> elsewhere(own.wrong, filled)
    text -> text
  }
  let focus = case whole {
    "" -> first(filled, own.wrong)
    _ -> ""
  }
  #(Within(id, entries, Ok(own.texts), own.wrong, focus, facts, False), whole)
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
  let #(_, own, _, _) = shared(children, "", "", "", [])
  let #(name, entries, local) = case asks {
    Ask(_, name, entries) | Search(_, name, entries) -> #(name, entries, False)
    Stay(name, entries) -> #(name, entries, True)
  }
  let id = case own, around {
    "", "" -> name
    "", _ -> around <> "-" <> name
    _, _ -> own
  }
  #(id, fixed(entries, filled(children), local))
}

fn fixed(entries: List(Entry), filled: List(Filled), local: Bool) -> List(#(String, String)) {
  case entries {
    [] -> []
    [Entry(name:, kept:, given:, ..), ..rest] -> {
      let rest = fixed(rest, filled, local)
      case kept && !fills(filled, name), given {
        False, _ -> rest
        // The judge needs to see every missing control of a local form, even when an
        // empty list or an optional field would send no value in another form.
        True, Ok([]) if local -> [#(name, ""), ..rest]
        True, Ok(texts) -> both(paired(name, texts), rest)
        True, Error(_) -> [#(name, ""), ..rest]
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

/// Controls, their parts and places for messages in page order. A form starts a new list,
/// so its message place never counts for the page around it.
fn places_in(children: List(Node(Anywhere)), rest: List(Node(Anywhere))) -> List(Node(Anywhere)) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = places_in(more, rest)
      case child {
        Element(_, own) | Labelled(_, _, own) | Anchor(_, own) | Box(_, _, own) | Pick(_, own) ->
          places_in(own, rest)
        Control(_, _, _, _, own) | Beside(_, _, own) -> [child, ..places_in(own, rest)]
        Choose(_, _, _) | MessagePlace -> [child, ..rest]
        _ -> rest
      }
    }
  }
}

/// What fills a field in these parts.
fn filled(children: List(Node(Anywhere))) -> List(Filled) {
  all_filled(places_in(children, []))
}

fn all_filled(parts: List(Node(Anywhere))) -> List(Filled) {
  case parts {
    [] -> []
    [Control(_, name, _, _, _), ..rest] -> [Filled(name, True), ..all_filled(rest)]
    [Choose(name, _, _), ..rest] -> [Filled(name, False), ..all_filled(rest)]
    [_, ..rest] -> all_filled(rest)
  }
}

/// The same, where words can stand beside a control only if the page has a place for them.
fn shown_beside(filled: List(Filled), facts: List(Fact)) -> List(Filled) {
  case filled {
    [] -> []
    [one, ..rest] -> {
      let shows = case fact(facts, one.name) {
        Ok(fact) -> one.shows && fact.faulted
        Error(_) -> False
      }
      [Filled(..one, shows:), ..shown_beside(rest, facts)]
    }
  }
}

/// What the Kit says about each field that has a control among these parts of a form.
fn facts(parts: List(Node(Anywhere)), form: String) -> List(Fact) {
  every_fact(parts, form, parts)
}

fn every_fact(
  parts: List(Node(Anywhere)),
  form: String,
  all: List(Node(Anywhere)),
) -> List(Fact) {
  case parts {
    [] -> []
    [Control(control, name, label, _, own), ..rest] -> {
      let #(hint, _, _, _) = settings(own, #("", "", "", False))
      let id = case shared(own, "", "", "", []) {
        #(_, "", _, _) -> form <> "-" <> name
        #(_, id, _, _) -> id
      }
      let has = fn(about) { has_place(all, about, name) }
      let fact = Fact(name, id, label, hint, control, has(LabelFor), has(HintFor), has(ErrorFor))
      [fact, ..every_fact(rest, form, all)]
    }
    [_, ..rest] -> every_fact(rest, form, all)
  }
}

fn has_place(parts: List(Node(Anywhere)), about: About, name: String) -> Bool {
  case parts {
    [] -> False
    [Beside(own, field, _), ..] if own == about && field == name -> True
    [_, ..rest] -> has_place(rest, about, name)
  }
}

fn fact(facts: List(Fact), name: String) -> Result(Fact, Nil) {
  case facts {
    [] -> Error(Nil)
    [one, ..] if one.name == name -> Ok(one)
    [_, ..rest] -> fact(rest, name)
  }
}

/// What is wrong with this field.
fn fault_of(wrong: List(Fault), fact: Fact) -> String {
  case fact.control {
    Select -> chosen(wrong, fact.name)
    _ -> about(wrong, fact.name)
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
    [Box(box, button, own), ..rest] -> {
      let left = offered(own, offers)
      // Nobody opens it for what it asked.
      case asks(own, True) && !leads(left) {
        True -> offered(rest, offers)
        False -> [Box(box, button, left), ..offered(rest, offers)]
      }
    }
    [own, ..rest] -> [own, ..offered(rest, offers)]
  }
}

/// Whether something in these parts leads on. A button that only closes them does not.
fn leads(children: List(Node(Anywhere))) -> Bool {
  case children {
    [] -> False
    [Element(_, own), ..rest] | [Labelled(_, _, own), ..rest] -> leads(own) || leads(rest)
    [Anchor(_, _), ..] | [Form(_, _), ..] | [Button(_, _), ..] | [Box(_, _, _), ..] -> True
    [SignIn(_, _), ..] | [SignOut(_), ..] | [Control(_, _, _, _, _), ..] -> True
    [_, ..rest] -> leads(rest)
  }
}

/// Whether a part of these asks an act, or is a form of a session if those count too.
fn asks(children: List(Node(Anywhere)), session: Bool) -> Bool {
  case children {
    [] -> False
    [Form(Ask(..), _), ..] | [Button(_, _), ..] -> True
    [SignIn(..), ..] | [SignOut(_), ..] if session -> True
    [Element(_, own), ..rest] | [Labelled(_, _, own), ..rest] | [Box(_, _, own), ..rest] ->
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
      case sent_by(own.form, senders(page, "", own.act, [])) {
        [_] -> Ok(Submission(..own, only: True))
        several ->
          case equals(several, own.texts) {
            [_] -> Ok(Submission(..own, only: False))
            _ -> Error(Nil)
          }
      }
  }
}

/// A form by its id and its fixed values.
type Sender =
  #(String, List(#(String, String)))

fn equals(all: List(Sender), own: List(#(String, String))) -> List(Sender) {
  case all {
    [] -> []
    [one, ..rest] ->
      case holds(own, one.1) {
        True -> [one, ..equals(rest, own)]
        False -> equals(rest, own)
      }
  }
}

fn sent_by(form: String, all: List(Sender)) -> List(Sender) {
  case all {
    [] -> []
    [one, ..rest] if one.0 == form -> [one, ..sent_by(form, rest)]
    [_, ..rest] -> sent_by(form, rest)
  }
}

/// Each form that asks the act with this name. The one to sign in has none, as in a Submission.
fn senders(
  children: List(Node(Anywhere)),
  around: String,
  act: String,
  rest: List(Sender),
) -> List(Sender) {
  case children {
    [] -> rest
    [child, ..more] -> {
      let rest = senders(more, around, act, rest)
      case child {
        Element(_, inside) | Labelled(_, _, inside) ->
          case shared(inside, "", "", "", []) {
            #(_, "", _, _) -> senders(inside, around, act, rest)
            #(_, id, _, _) -> senders(inside, id, act, rest)
          }
        Box(box, button, inside) ->
          senders(inside, box_id(box, button, inside, around).1, act, rest)
        Form(Ask(_, name, _) as asks, inside) if name == act -> [
          identity(asks, inside, around),
          ..rest
        ]
        Button(Ask(_, name, _) as asks, children) if name == act ->
          case off(children) {
            True -> rest
            False -> [identity(asks, [], around), ..rest]
          }
        SignIn(_, _) if act == "" -> [#("", []), ..rest]
        _ -> rest
      }
    }
  }
}

/// The settings of a control: its hint, its example, its purpose, and whether a number can be
/// negative.
fn settings(all: List(Node(Anywhere)), own: Settings) -> Settings {
  let #(hint, example, purpose, signed) = own
  case all {
    [] -> own
    [Hint(hint), ..rest] -> settings(rest, #(hint, example, purpose, signed))
    [Placeholder(example), ..rest] -> settings(rest, #(hint, example, purpose, signed))
    [Autocomplete(purpose), ..rest] -> settings(rest, #(hint, example, purpose, signed))
    [Signed, ..rest] -> settings(rest, #(hint, example, purpose, True))
    [_, ..rest] -> settings(rest, own)
  }
}

type Settings =
  #(String, String, String, Bool)

/// What the Kit says about a field, at the place that the page has for it.
fn at_its_place(
  about: About,
  name: String,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  case about {
    Optional | Required ->
      case entry(context.form, name) {
        Ok(entry) if entry.needed == { about == Required } ->
          before_words("span", "", "", children, context, rest)
        _ -> rest
      }
    LabelFor | HintFor | ErrorFor ->
      case context.form {
        Within(facts:, wrong:, local:, ..) ->
          case fact(facts, name) {
            Ok(fact) if local -> said_here(about, fact, children, context, rest)
            Ok(fact) -> said_about(about, fact, wrong, children, context, rest)
            Error(_) -> rest
          }
        Outside -> rest
      }
  }
}

fn said_about(
  about: About,
  fact: Fact,
  wrong: List(Fault),
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  case about {
    HintFor ->
      case fact.hint {
        "" -> rest
        hint -> before_words("small", fact.id <> "-hint", hint, children, context, rest)
      }
    ErrorFor ->
      case fault_of(wrong, fact) {
        "" -> rest
        fault -> before_words("strong", fact.id <> "-error", fault, children, context, rest)
      }
    _ ->
      case is_group(fact.control) {
        // The group has the words itself, so it never takes those of another one with its id.
        True -> before_words("span", "", fact.label, children, context, rest)
        False -> {
          let #(class, id, lang, data) = shared(children, "", "", "", [])
          let inside = nodes(children, context, [escaped(fact.label), "</label>", ..rest])
          let tag = attributes(#(class, id, lang, data), inside)
          ["<label", ..attribute("for", fact.id, tag)]
        }
      }
  }
}

/// The same in a local form. The stylesheet decides alone how these look, so they have no look of
/// their own, and the words of a mistake are always there.
fn said_here(
  about: About,
  fact: Fact,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  case about, fact.hint {
    HintFor, "" -> rest
    HintFor, hint -> before_words("span", fact.id <> "-hint", hint, children, context, rest)
    ErrorFor, _ -> before_words("span", fact.id <> "-error", "", children, context, rest)
    _, _ -> said_about(about, fact, [], children, context, rest)
  }
}

fn is_group(control: Control) -> Bool {
  control == Radios || control == Ticks
}

/// An element with these parts and these words behind them.
fn before_words(
  tag: String,
  id: String,
  words: String,
  children: List(Node(Anywhere)),
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(class, own, lang, data) = shared(children, "", "", "", [])
  let id = case id {
    "" -> own
    _ -> id
  }
  let inside = nodes(children, context, [escaped(words), "</", tag, ">", ..rest])
  ["<", tag, ..attributes(#(class, id, lang, data), inside)]
}

/// A control alone. What a person hears for it comes from the places of the page that are about
/// its field. Without a place for its label or its hint the control says them itself, and the
/// judge asks where they are.
fn shown(
  control: Control,
  entry: Entry,
  fact: Fact,
  choices: List(Choice(Raw)),
  all: List(Node(Anywhere)),
  form: Place,
  context: Context,
  rest: List(String),
) -> List(String) {
  let #(typed, wrong, focus, local) = case form {
    Within(typed:, wrong:, focus:, local:, ..) -> #(typed, wrong, focus, local)
    Outside -> #(Error(Nil), [], "", False)
  }
  let Entry(name:, kind:, needed:, given:, ..) = entry
  let id = fact.id
  let #(class, _, lang, data) = shared(all, "", "", "", [])
  let #(hint, example, purpose, signed) = settings(all, #("", "", "", False))
  let fault = fault_of(wrong, fact)
  let given = case typed, given {
    Ok(all), _ -> texts(all, name)
    Error(_), Ok(texts) -> texts
    Error(_), Error(_) -> []
  }
  let described = case hint != "" && fact.hinted, { local || fault != "" } && fact.faulted {
    False, False -> ""
    True, False -> id <> "-hint"
    False, True -> id <> "-error"
    True, True -> id <> "-hint " <> id <> "-error"
  }
  // What each control has, and what only one of them can have.
  let state = fn(rest) {
    let rest = flag("aria-invalid=\"true\"", fault != "", rest)
    let rest = attribute("aria-describedby", described, rest)
    let rest = case fact.hinted {
      True -> rest
      False -> words("aria-description", hint, rest)
    }
    // The browser itself refuses an empty field of a local form.
    case local && !is_group(control) {
      True -> flag("required=\"\"", needed, rest)
      False -> flag("aria-required=\"true\"", needed, rest)
    }
  }
  let named = fn(rest) {
    let rest = flag("autofocus=\"\"", focus == name, rest)
    let rest = case fact.labelled {
      True -> state(rest)
      False -> words("aria-label", fact.label, state(rest))
    }
    attribute("id", id, attribute("name", name, rest))
  }
  // The rest of the tag, with the class of the author at its end.
  let look = fn(rest) { attributes(#(class, "", lang, data), rest) }
  let line = fn(kind, keyboard) {
    let end = attribute("inputmode", keyboard, words("placeholder", example, look(rest)))
    let end = case local {
      True -> attribute("pattern", pattern(control, kind, needed), end)
      False -> end
    }
    let end = valued(only(given), attribute("autocomplete", purpose, end))
    ["<input type=\"", kind, "\"", ..named(end)]
  }
  case control {
    Line -> line(typed_as(purpose), "")
    // An input of the type number throws away what is no number, and nobody could show it
    // again. The keys for digits have no minus on every phone.
    Whole if signed -> line("text", "")
    Whole -> line("text", "numeric")
    Date -> line("date", "")
    // The browser keeps it for the person, and the page never has it.
    Password -> [
      "<input type=\"password\"",
      ..named([" autocomplete=\"current-password\"", ..look(rest)])
    ]
    Area -> {
      // A parser drops one line break after this tag.
      let end = look(["\n", escaped(only(given)), "</textarea>", ..rest])
      let end = attribute("autocomplete", purpose, words("placeholder", example, end))
      ["<textarea", ..named(end)]
    }
    Tick -> {
      let end = valued("true", flag("checked=\"\"", has(given, "true"), look(rest)))
      let box = ["<input type=\"checkbox\"", ..named(end)]
      case local {
        True -> box
        False -> hidden(name, "false", box)
      }
    }
    Select -> {
      let options = options(choices, kind, given, ["</select>", ..rest])
      // Without it a browser takes the first choice, and nobody sees that nobody chose it.
      let options = case needed && any(choices, kind, given) {
        True -> options
        False -> ["<option value=\"\"></option>", ..options]
      }
      ["<select", ..named(attribute("autocomplete", purpose, look(options)))]
    }
    Radios | Ticks -> {
      let #(input, role) = case control {
        Radios -> #("radio", [" role=\"radiogroup\""])
        _ -> #("checkbox", [])
      }
      let parts = case focus == name {
        True -> first_chosen(all)
        False -> all
      }
      let group = Ok(Group(input:, name:, kind:, given:, needed: local && needed && control == Radios))
      let inside = nodes(parts, Context(..context, group:), ["</fieldset>", ..rest])
      // The script tells two groups apart by the id.
      let start = attributes(#(class, id, lang, data), inside)
      // A group of boxes has no state of its own that a person could hear.
      let start = case control, fact.hinted {
        Radios, _ -> state(start)
        _, True -> attribute("aria-describedby", described, start)
        _, False -> words("aria-description", hint, attribute("aria-describedby", described, start))
      }
      let start = case fact.labelled {
        True -> words("aria-label", fact.label, start)
        False -> start
      }
      ["<fieldset", ..both(role, start)]
    }
  }
}

/// What the browser accepts in a text field of a local form, as `filled` of packages/core/pages.erl
/// reads the same field of an act: some sign that is no space, and a whole number.
fn pattern(control: Control, kind: String, needed: Bool) -> String {
  case control, kind {
    Whole, _ -> "\\s*[+\\-]?\\d{1,39}\\s*"
    Line, "text" | Line, "tel" if needed -> ".*\\S.*"
    _, _ -> ""
  }
}

/// These parts with the focus on the first choice.
fn first_chosen(parts: List(Node(Anywhere))) -> List(Node(Anywhere)) {
  case parts {
    [] -> []
    [Pick(value, own), ..rest] -> [Pick(value, [Own("focus", " autofocus=\"\""), ..own]), ..rest]
    [Element(tag, own), ..rest] ->
      case holds_choice(own) {
        True -> [Element(tag, first_chosen(own)), ..rest]
        False -> [Element(tag, own), ..first_chosen(rest)]
      }
    [Labelled(tag, name, own), ..rest] ->
      case holds_choice(own) {
        True -> [Labelled(tag, name, first_chosen(own)), ..rest]
        False -> [Labelled(tag, name, own), ..first_chosen(rest)]
      }
    [one, ..rest] -> [one, ..first_chosen(rest)]
  }
}

fn holds_choice(parts: List(Node(Anywhere))) -> Bool {
  case parts {
    [] -> False
    [Pick(_, _), ..] -> True
    [Element(_, own), ..rest] | [Labelled(_, _, own), ..rest] -> holds_choice(own) || holds_choice(rest)
    [_, ..rest] -> holds_choice(rest)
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

/// The class, the id, the language and the values for the stylesheet.
type Look =
  #(String, String, String, List(#(String, String)))

fn attributes(own: Look, rest: List(String)) -> List(String) {
  let #(class, id, lang, data) = own
  let rest = valued_as(data, [">", ..rest])
  attribute("class", class, attribute("id", id, attribute("lang", lang, rest)))
}

fn valued_as(data: List(#(String, String)), rest: List(String)) -> List(String) {
  case data {
    [] -> rest
    [#(name, text), ..more] -> [
      " data-",
      name,
      "=\"",
      escaped(text),
      "\"",
      ..valued_as(more, rest)
    ]
  }
}

/// These values without the one with this name.
fn without(data: List(#(String, String)), name: String) -> List(#(String, String)) {
  case data {
    [] -> []
    [#(own, _), ..rest] if own == name -> without(rest, name)
    [one, ..rest] -> [one, ..without(rest, name)]
  }
}

/// Whether this is a name for a value. The Kit has said so for each one in the source, and
/// keeps those with its own name for itself.
fn names_value(name: BitArray) -> Bool {
  case name {
    <<"aiv":utf8, _:bytes>> -> False
    _ -> plain_name(name)
  }
}

fn plain_name(name: BitArray) -> Bool {
  case name {
    <<n, rest:bytes>> if n >= 97 && n <= 122 || n >= 48 && n <= 57 || n == 45 ->
      rest == <<>> || plain_name(rest)
    _ -> False
  }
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

// Classes add up. Of several ids, languages or values with one name the last one counts.
fn shared(
  children: List(Node(Anywhere)),
  class: String,
  id: String,
  lang: String,
  data: List(#(String, String)),
) -> Look {
  case children {
    [] -> #(class, id, lang, data)
    [Class(""), ..rest] -> shared(rest, class, id, lang, data)
    [Class(more), ..rest] if class != "" -> shared(rest, class <> " " <> more, id, lang, data)
    [Class(class), ..rest] -> shared(rest, class, id, lang, data)
    [Looked(Dressed(name)), ..rest] -> {
      // Only the judge puts the place of this element first. Mark its looks here,
      // at the time of writing, so that equal parts stay equal in the program.
      let rule = "aiv-look-" <> name
      let more = case class {
        "aiv-part:" <> _ -> "aiv-part:look=" <> name <> " " <> rule
        _ -> rule
      }
      shared([Class(more), ..rest], class, id, lang, data)
    }
    [Id(id), ..rest] -> shared(rest, class, id, lang, data)
    [Lang(lang), ..rest] -> shared(rest, class, id, lang, data)
    [Data(name, value), ..rest] ->
      case names_value(<<name:utf8>>) {
        True -> shared(rest, class, id, lang, [#(name, value), ..without(data, name)])
        False -> shared(rest, class, id, lang, data)
      }
    [_, ..rest] -> shared(rest, class, id, lang, data)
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

@external(erlang, "binary", "last")
fn final(text: String) -> Int

@external(erlang, "erlang", "trunc")
fn trunc(number: Float) -> Int

@external(erlang, "erlang", "float")
fn float(number: Int) -> Float

type Decimals {
  Short
}

@external(erlang, "erlang", "float_to_binary")
fn decimals(number: Float, how: List(Decimals)) -> String

// The text that says a value of a field.
@external(erlang, "aiv@pages", "said")
fn said(kind: Kind, value: Raw) -> String

@external(erlang, "lists", "append")
fn both(first: List(a), second: List(a)) -> List(a)

@external(erlang, "erlang", "iolist_to_binary")
fn join(parts: List(part)) -> String

type Option {
  Global
  TrimAll
  Unicode
  Ucp
  Caseless
  /// Where to begin, in bytes.
  Offset(Int)
}

/// Where the text stands in the other one, and how long it is, in bytes.
type Found(place) {
  Match(place)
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
fn search(text: String, pattern: String, options: List(Option)) -> Found(List(#(Int, Int)))

// What a person hears. The reader takes the text of a page, as a browser does, so it also
// reads what a host adds. `aivk judge` and `aivk walk` get their tree from here, and so do
// the lines of `heard` and of a case. The roles and the names follow the HTML Accessibility
// API Mappings, and `just judge-check` compares them with Chromium.

/// An element as a browser has it, or a text if it has no tag. Each start and each end of a
/// block begins another run of text. `notes` are its hint and what is wrong with it.
type Part {
  Part(
    tag: String,
    text: String,
    own: List(#(String, String)),
    run: Int,
    role: String,
    name: String,
    notes: List(String),
    children: List(Part),
  )
}

/// An element that has not ended, with its children in reverse. `section` says whether it
/// stands in an article, aside, nav or section, and `inner` whether in one of them or main.
/// `kept` is for the spaces of a pre.
type Open {
  /// `drawn` says whether a drawing is around it.
  Open(part: Part, section: Bool, inner: Bool, kept: Bool, drawn: Bool)
}

/// The page in this text. aiv/html writes each thing in one way, so whatever is written in
/// another way is an error of the Kit.
fn tree(html: String) -> Result(Part, Nil) {
  case cut(html, ["<"], [Global]) {
    ["", "!doctype html>", ..rest] -> {
      let start = Part("", "", [], 0, "", "", [], [])
      case grown(rest, [Open(start, False, False, False, False)], 0, False) {
        Ok(Part(tag: "html", ..) as page) -> Ok(named(page, index(indexed([page], [])), []))
        _ -> Error(Nil)
      }
    }
    _ -> Error(Nil)
  }
}

/// Take one tag with the text behind it. `shown` says whether this run shows anything yet.
fn grown(rest: List(String), open: List(Open), run: Int, shown: Bool) -> Result(Part, Nil) {
  case rest, open {
    [], [Open(part: Part(children: [page], ..), ..)] -> Ok(page)
    ["/" <> ended, ..rest], [top, Open(part: around, ..) as parent, ..more] ->
      case cut(ended, [">"], []) {
        [tag, text] if tag == top.part.tag -> {
          let part = Part(..top.part, children: reversed(top.part.children, []))
          let around = Part(..around, children: [part, ..around.children])
          let open = [Open(..parent, part: around), ..more]
          case block(tag), tag {
            True, _ -> worded(text, rest, open, run + 1, False)
            // It shows in its line, also without a word.
            _, "button" -> worded(text, rest, open, run, True)
            _, _ -> worded(text, rest, open, run, shown)
          }
        }
        _ -> Error(Nil)
      }
    [started, ..rest], [Open(part: around, ..) as parent, ..more] ->
      case cut(started, [">"], []) {
        [tag, text] ->
          case started_as(tag, parent, run) {
            Error(_) -> Error(Nil)
            Ok(own) -> {
              let run = own.part.run
              let shown = control(own.part.tag) || shown && !block(own.part.tag)
              case void(own.part.tag), broken(own.part.tag), text {
                True, _, _ -> {
                  let around = Part(..around, children: [own.part, ..around.children])
                  worded(text, rest, [Open(..parent, part: around), ..more], run, shown)
                }
                // A parser drops the line break after these tags.
                _, True, "\n" <> text -> worded(text, rest, [own, ..open], run, shown)
                _, True, _ -> Error(Nil)
                _, _, _ -> worded(text, rest, [own, ..open], run, shown)
              }
            }
          }
        _ -> Error(Nil)
      }
    _, _ -> Error(Nil)
  }
}

/// The text behind a tag, without the spaces that a browser drops at the edges of a block.
fn worded(
  text: String,
  rest: List(String),
  open: List(Open),
  run: Int,
  shown: Bool,
) -> Result(Part, Nil) {
  case text, open, plain_text(text) {
    "", _, _ -> grown(rest, open, run, shown)
    _, [Open(part: around, kept:, ..) as parent, ..more], Ok(text) -> {
      let text = case shown || kept {
        True -> text
        False -> started_late(text)
      }
      let text = case text != "" && !kept && ends(rest) {
        True -> ended_early(text)
        False -> text
      }
      let own = Part("", text, [], run, "text", "", [], [])
      let around = Part(..around, children: [own, ..around.children])
      // Of two spaces in a row a browser keeps the first, whatever stands between them.
      let shown = case text {
        "" -> shown
        _ -> kept || !gap(final(text))
      }
      grown(rest, [Open(..parent, part: around), ..more], run, shown)
    }
    _, _, _ -> Error(Nil)
  }
}

fn gap(byte: Int) -> Bool {
  byte == 32 || byte == 10 || byte == 9 || byte == 13 || byte == 12
}

/// Whether nothing more shows in this run of text. Only a text asks, and it looks no further
/// than the next one.
fn ends(rest: List(String)) -> Bool {
  case rest {
    [] -> True
    [next, ..rest] ->
      case cut(next, [">"], []) {
        [tag, text] -> {
          let #(ended, tag) = case tag {
            "/" <> tag -> #(True, tag)
            _ -> #(False, parted(tag).0)
          }
          case block(tag), !ended && control(tag) || text != "" {
            True, _ -> True
            _, True -> False
            _, _ -> ends(rest)
          }
        }
        _ -> True
      }
  }
}

fn started_as(text: String, parent: Open, run: Int) -> Result(Open, Nil) {
  let #(tag, attributes) = case cut(text, [" "], []) {
    [tag, rest] -> #(tag, pairs(cut(rest, ["\""], [Global])))
    _ -> #(text, Ok([]))
  }
  let run = case block(tag) {
    True -> run + 1
    False -> run
  }
  case attributes {
    Error(_) -> Error(Nil)
    Ok(own) -> {
      let part = Part(tag, "", own, run, "", "", [], [])
      case role(part, parent) {
        Error(_) -> Error(Nil)
        Ok(role) -> {
          let section = case tag {
            // html.group is none, because its role says so.
            "article" | "aside" | "nav" -> True
            "section" -> role == ""
            _ -> False
          }
          let kept = case tag {
            "pre" | "textarea" -> True
            _ -> parent.kept && !block(tag)
          }
          Ok(Open(
            part: Part(..part, role:),
            section: parent.section || section,
            inner: parent.inner || section || tag == "main",
            kept:,
            drawn: parent.drawn || tag == "svg",
          ))
        }
      }
    }
  }
}

/// The attributes of a tag, from the pieces between its quotes.
fn pairs(pieces: List(String)) -> Result(List(#(String, String)), Nil) {
  case pieces {
    [""] -> Ok([])
    [" " <> name, ..rest] -> pairs([name, ..rest])
    [name, value, ..rest] ->
      case cut(name, ["="], []), plain_text(value), pairs(rest) {
        [name, ""], Ok(value), Ok(more) -> Ok([#(name, value), ..more])
        _, _, _ -> Error(Nil)
      }
    _ -> Error(Nil)
  }
}

/// A text without the references that `escaped` writes.
fn plain_text(text: String) -> Result(String, Nil) {
  case cut(text, ["&"], [Global]) {
    [_] -> Ok(text)
    [first, ..rest] ->
      case references(rest) {
        Ok(rest) -> Ok(join([first, ..rest]))
        Error(_) -> Error(Nil)
      }
    [] -> Ok("")
  }
}

fn references(pieces: List(String)) -> Result(List(String), Nil) {
  case pieces {
    [] -> Ok([])
    [piece, ..rest] ->
      case piece, references(rest) {
        "amp;" <> text, Ok(rest) -> Ok(["&", text, ..rest])
        "lt;" <> text, Ok(rest) -> Ok(["<", text, ..rest])
        "gt;" <> text, Ok(rest) -> Ok([">", text, ..rest])
        "quot;" <> text, Ok(rest) -> Ok(["\"", text, ..rest])
        "#13;" <> text, Ok(rest) -> Ok(["\r", text, ..rest])
        _, _ -> Error(Nil)
      }
  }
}

/// Whether a browser puts it on lines of its own.
fn block(tag: String) -> Bool {
  case tag {
    "body" | "main" | "header" | "nav" | "section" | "article" | "aside" | "footer" -> True
    "div" | "blockquote" | "details" | "summary" | "figure" | "figcaption" -> True
    "dialog" | "legend" -> True
    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "pre" | "hr" -> True
    "ul" | "ol" | "li" | "dl" | "dt" | "dd" | "table" | "caption" -> True
    "thead" | "tbody" | "tfoot" | "tr" | "th" | "td" | "form" | "fieldset" -> True
    _ -> False
  }
}

fn void(tag: String) -> Bool {
  case tag {
    "meta" | "link" | "img" | "br" | "hr" | "input" -> True
    _ -> False
  }
}

fn broken(tag: String) -> Bool {
  tag == "pre" || tag == "textarea"
}

/// What shows in a line of text and is none.
fn control(tag: String) -> Bool {
  case tag {
    "img" | "svg" | "progress" | "q" | "input" | "select" | "textarea" -> True
    _ -> False
  }
}

/// The role of an element. Without one nothing tells a person that it is there.
fn role(part: Part, around: Open) -> Result(String, Nil) {
  case part.tag {
    // A drawing is one image for whoever hears it.
    _ if around.drawn -> Ok("")
    "html" | "head" | "title" | "meta" | "link" | "body" -> Ok("")
    "main" -> Ok("main")
    "header" if around.inner -> Ok("sectionheader")
    "header" -> Ok("banner")
    "footer" if around.inner -> Ok("sectionfooter")
    "footer" -> Ok("contentinfo")
    "nav" -> Ok("navigation")
    "article" -> Ok("article")
    "aside" ->
      case around.section && !marked(part, "aria-label") {
        True -> Ok("")
        False -> Ok("complementary")
      }
    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" -> Ok("heading")
    "p" ->
      case got(part, "role") {
        "" -> Ok("paragraph")
        role -> Ok(role)
      }
    "form" -> Ok("form")
    "fieldset" ->
      case got(part, "role") {
        "" -> Ok("group")
        role -> Ok(role)
      }
    "button" -> Ok("button")
    "textarea" -> Ok("textbox")
    "select" -> Ok("combobox")
    "option" -> Ok("option")
    "input" ->
      case got(part, "type") {
        "text" | "email" | "tel" | "url" | "password" -> Ok("textbox")
        "date" -> Ok("date")
        "checkbox" -> Ok("checkbox")
        "radio" -> Ok("radio")
        "hidden" -> Ok("")
        _ -> Error(Nil)
      }
    "dialog" -> Ok("dialog")
    "section" ->
      case got(part, "role"), marked(part, "aria-labelledby") {
        "", True -> Ok("region")
        role, _ -> Ok(role)
      }
    // A popover says that it is a group, and html.group too.
    "div" -> Ok(got(part, "role"))
    "svg" ->
      case got(part, "role") {
        "img" -> Ok("image")
        _ -> Ok("")
      }
    "progress" -> Ok("progressbar")
    "output" -> Ok("status")
    "blockquote" -> Ok("blockquote")
    "details" -> Ok("group")
    "summary" -> Ok("summary")
    "figure" -> Ok("figure")
    "figcaption" -> Ok("figcaption")
    "ul" | "ol" -> Ok("list")
    "li" -> Ok("listitem")
    "dl" -> Ok("terms")
    "dt" -> Ok("term")
    "dd" -> Ok("definition")
    "table" -> Ok("table")
    "caption" -> Ok("caption")
    "tr" -> Ok("row")
    "td" -> Ok("cell")
    "th" ->
      case got(part, "scope") {
        "col" -> Ok("columnheader")
        "row" -> Ok("rowheader")
        _ -> Error(Nil)
      }
    "a" -> Ok("link")
    // A blank text says that there is nothing to know. No text at all does not.
    "img" ->
      case marked(part, "alt") && collapsed(got(part, "alt")) == "" {
        True -> Ok("")
        False -> Ok("image")
      }
    "br" -> Ok("break")
    "hr" -> Ok("separator")
    "strong" -> Ok("strong")
    "em" -> Ok("emphasis")
    "code" -> Ok("code")
    "mark" -> Ok("mark")
    "sub" -> Ok("subscript")
    "sup" -> Ok("superscript")
    "time" -> Ok("time")
    "span" | "legend" -> Ok("")
    "thead" | "tbody" | "tfoot" | "pre" | "small" -> Ok("")
    "cite" | "q" | "kbd" | "label" -> Ok("")
    _ -> Error(Nil)
  }
}

fn got(part: Part, name: String) -> String {
  only(texts(part.own, name))
}

fn marked(part: Part, name: String) -> Bool {
  texts(part.own, name) != []
}

/// The parts with an id, the labels that name one and the fields that refer to notes.
type Index

type Key {
  WithId(String)
  LabelOf(String)
  DescribedBy(String)
}

fn indexed_notes(
  ids: List(String),
  field: Part,
  rest: List(#(Key, Result(Part, Nil))),
) -> List(#(Key, Result(Part, Nil))) {
  case ids {
    [] -> rest
    [id, ..more] -> [#(DescribedBy(id), Ok(field)), ..indexed_notes(more, field, rest)]
  }
}

/// The first part with an id counts, so it goes in last.
fn indexed(
  parts: List(Part),
  rest: List(#(Key, Result(Part, Nil))),
) -> List(#(Key, Result(Part, Nil))) {
  case parts {
    [] -> rest
    [part, ..more] -> {
      let rest = case part.tag == "label" && marked(part, "for") {
        True -> [#(LabelOf(got(part, "for")), Ok(part)), ..rest]
        False -> rest
      }
      let rest = case marked(part, "id") {
        True -> [#(WithId(got(part, "id")), Ok(part)), ..rest]
        False -> rest
      }
      let rest = indexed_notes(noted_among([part], []), part, rest)
      indexed(more, indexed(part.children, rest))
    }
  }
}

/// These parts with their names and notes. `around` is the label that holds them.
fn named(part: Part, index: Index, around: List(Part)) -> Part {
  let around = case part.tag {
    "label" -> [part]
    _ -> around
  }
  let name = case part.role {
    "textbox" | "date" | "combobox" | "checkbox" | "radio" ->
      case find(LabelOf(got(part, "id")), index, Error(Nil)), around {
        Ok(label), _ | _, [label] -> said_in(label)
        _, _ -> own_name(part)
      }
    _ ->
      case find(WithId(got(part, "aria-labelledby")), index, Error(Nil)) {
        Ok(heading) -> said_in(heading)
        Error(_) -> own_name(part)
      }
  }
  let notes = case got(part, "aria-describedby") {
    "" -> said_if(collapsed(got(part, "aria-description")))
    ids -> noted_by(cut(ids, [" "], [Global]), index)
  }
  // A local hint or error belongs to the field that names it, also in another wrapper
  // and with an id of the author's choice. An unrelated span keeps its own words.
  let role = case part.tag {
    "span" ->
      case find(DescribedBy(got(part, "id")), index, Error(Nil)) {
        Ok(_) -> "note"
        Error(_) -> part.role
      }
    _ -> part.role
  }
  Part(..part, role:, name:, notes:, children: all_named(part.children, index, around))
}

fn all_named(parts: List(Part), index: Index, around: List(Part)) -> List(Part) {
  case parts {
    [] -> []
    [part, ..rest] -> [named(part, index, around), ..all_named(rest, index, around)]
  }
}

fn noted_by(ids: List(String), index: Index) -> List(String) {
  case ids {
    [] -> []
    [id, ..rest] ->
      case find(WithId(id), index, Error(Nil)) {
        Ok(part) -> [said_in(part), ..noted_by(rest, index)]
        Error(_) -> noted_by(rest, index)
      }
  }
}

/// The name that a part has without a label.
fn own_name(part: Part) -> String {
  case marked(part, "aria-label"), part.role {
    True, _ -> collapsed(got(part, "aria-label"))
    _, "image" -> collapsed(got(part, "alt"))
    _, "table" -> said_in_first(part.children, "caption")
    _, "group" if part.tag == "fieldset" -> said_in_first(part.children, "legend")
    _, role ->
      case says_itself(role) {
        True -> words_of(part, True)
        False -> ""
      }
  }
}

/// Whether what is in a part is its name.
fn says_itself(role: String) -> Bool {
  case role {
    "link" | "heading" | "term" | "cell" | "columnheader" | "rowheader" -> True
    "button" | "option" | "summary" | "heading " <> _ -> True
    _ -> False
  }
}

fn said_in_first(parts: List(Part), tag: String) -> String {
  case parts {
    [] -> ""
    [part, ..] if part.tag == tag -> words_of(part, True)
    [_, ..rest] -> said_in_first(rest, tag)
  }
}

/// The text in a part, with one space for each gap.
fn said_in(part: Part) -> String {
  words_of(part, False)
}

fn words_of(part: Part, naming: Bool) -> String {
  let quiet = Spoken([], Error(Nil), False)
  collapsed(join(reversed(gathered(part, naming, quiet).out, [])))
}

/// What stands before the next part of a name: the texts in reverse, the run of the last part
/// and whether it is a button or an image that says nothing, and whether the last words are a
/// label, such as the text of an image.
type Spoken {
  Spoken(out: List(String), last: Result(#(Int, Bool), Nil), label: Bool)
}

/// Add the text in a part, or what a name takes of it.
fn gathered(part: Part, naming: Bool, before: Spoken) -> Spoken {
  let own = marked(part, "lang") || marked(part, "id") && part.tag != "img"
  case part.role {
    // A drawing that says nothing is not there at all.
    "" if part.tag == "svg" -> before
    // An aside without a name is no landmark in another part, and still in no name.
    "" if part.tag == "aside" && naming -> joined(part, [], True, before)
    // Nobody notices this part, so what is in it stands beside it.
    "" if !own -> inside(part, naming, before)
    role -> {
      let group = part.tag == "section" && role == "group"
      let apart = naming && { set_apart(role) || group }
      let named = naming && marked(part, "aria-label")
      let written = case role {
        "text" -> said_if(part.text)
        "break" -> ["\n"]
        "image" if part.tag == "svg" -> said_if(got(part, "aria-label"))
        "image" -> said_if(got(part, "alt"))
        // A name around it takes the number.
        "progressbar" -> said_if(got(part, "value"))
        _ if apart || named -> said_if(own_name(part))
        _ -> inside(part, naming, Spoken([], Error(Nil), False)).out
      }
      case role {
        // It stands apart from what is right beside it, also if that has no words.
        "button" | "status" -> {
          let after = joined(part, written, True, before)
          Spoken(..after, last: Ok(#(part.run, True)), label: False)
        }
        "image" | "progressbar" -> joined(part, written, True, before)
        _ -> joined(part, written, apart || named, before)
      }
    }
  }
}

/// Chromium leaves the text of these roles out of the name of a link or a cell around them, and
/// takes only the name that they have themselves, such as the caption of a table.
fn set_apart(role: String) -> Bool {
  case role {
    "article" | "banner" | "blockquote" | "complementary" -> True
    "figure" | "navigation" | "sectionheader" | "table" | "status" -> True
    _ -> False
  }
}

fn said_if(text: String) -> List(String) {
  case text {
    "" -> []
    _ -> [text]
  }
}

fn inside(part: Part, naming: Bool, before: Spoken) -> Spoken {
  // What a control holds is its value and no text of the page.
  case part.tag {
    "textarea" | "select" -> before
    // The browser writes these around the text.
    "q" -> {
      let before = joined(part, ["“"], False, before)
      joined(part, ["”"], False, all_gathered(part.children, naming, before))
    }
    _ ->
      case marked(part, "hidden") || opens(part) {
        True -> before
        False -> all_gathered(part.children, naming, before)
      }
  }
}

/// A popover or a dialog. Until somebody opens it, nothing around it has its words.
fn opens(part: Part) -> Bool {
  part.role == "dialog" || part.tag == "div" && part.role == "group"
}

fn all_gathered(parts: List(Part), naming: Bool, before: Spoken) -> Spoken {
  case parts {
    [] -> before
    [part, ..rest] -> all_gathered(rest, naming, gathered(part, naming, before))
  }
}

/// Add what a part says, after a space if a browser hears it apart from what stands before.
fn joined(part: Part, written: List(String), label: Bool, before: Spoken) -> Spoken {
  let apart = case before.last {
    Ok(#(run, silent)) -> run != part.run || silent || before.label || label
    Error(_) -> False
  }
  case written {
    [] -> Spoken(..before, last: Ok(#(part.run, part.tag == "img" || part.tag == "svg")))
    _ if apart && before.out != [] ->
      Spoken(both(written, [" ", ..before.out]), Ok(#(part.run, False)), label)
    _ -> Spoken(both(written, before.out), Ok(#(part.run, False)), label)
  }
}

/// One thing that a person hears, and what stands in it: a part with its role and its name,
/// a text, or what a part is, such as `required`. `words` is what it adds to the text of the
/// page, and `run` where that stands. A part whose name is what is in it adds nothing.
type Heard {
  Heard(role: String, name: String, words: String, run: Int, inside: List(Heard))
}

/// The page as a person hears it.
fn spoken(page: Part) -> Heard {
  let head = case page.children {
    [head, ..] -> head.children
    [] -> []
  }
  let title = said_in_first(head, "title")
  let address = case address_in(head) {
    "" -> []
    address -> [state("address", address)]
  }
  // Of a page that a browser cuts nobody knows the rest.
  let content = case fits([page], 512) {
    True -> heard_in(page)
    False -> []
  }
  let about = [state("language", got(page, "lang")), ..address]
  Heard("page", title, title, 0, both(about, content))
}

/// A page of a site has its address in the head.
fn address_in(head: List(Part)) -> String {
  case head {
    [] -> ""
    [part, ..rest] ->
      case got(part, "rel") {
        "canonical" -> got(part, "href")
        _ -> address_in(rest)
      }
  }
}

/// Chromium keeps no more elements open than this, and puts what is deeper beside them.
fn fits(parts: List(Part), left: Int) -> Bool {
  case parts {
    [] -> True
    [Part(tag: "", ..), ..rest] -> fits(rest, left)
    [part, ..rest] -> left > 0 && fits(part.children, left - 1) && fits(rest, left)
  }
}

fn state(role: String, name: String) -> Heard {
  Heard(role, name, "", 0, [])
}

/// What was heard so far, in reverse, and the text that goes on.
type Hearing {
  Hearing(done: List(Heard), text: List(String), run: Int)
}

fn flushed(before: Hearing) -> Hearing {
  case before.text {
    [] -> before
    text -> {
      let words = join(reversed(text, []))
      Hearing([Heard("text", collapsed(words), words, before.run, []), ..before.done], [], 0)
    }
  }
}

/// The ids of the words that are said with a control, and not by themselves.
fn noted_among(parts: List(Part), rest: List(String)) -> List(String) {
  case parts {
    [] -> rest
    [part, ..more] ->
      case got(part, "aria-describedby") {
        "" -> noted_among(more, rest)
        ids -> noted_among(more, both(cut(ids, [" "], [Global]), rest))
      }
  }
}

fn each_heard(parts: List(Part), noted: List(String), before: Hearing) -> Hearing {
  case parts {
    [] -> before
    [part, ..rest] -> each_heard(rest, noted, heard_part(part, noted, before))
  }
}

fn heard_part(part: Part, noted: List(String), before: Hearing) -> Hearing {
  case part.tag, part.role {
    _, "text" -> more_text(part.text, part.run, before)
    "br", _ -> more_text("\n", part.run, before)
    "img", "image" | "svg", "image" ->
      added(Heard("image", part.name, " " <> part.name <> " ", part.run, []), before)
    "progress", role -> added(Heard(role, part.name, part.name, 0, states(part)), before)
    // The table has said its caption, and the fields their legend.
    "img", _ | "svg", _ | "input", "" | "caption", _ | "legend", _ | "head", _ -> before
    _, "note" -> before
    // A control says its label and its notes itself.
    "label", _ -> each_heard(ticks(part.children, []), [], before)
    "small", _ | "strong", _ ->
      case marked(part, "id") && has(noted, got(part, "id")) {
        True -> before
        False -> goes_on(part, before)
      }
    "q", _ -> more_text("”", part.run, goes_on(part, more_text("“", part.run, before)))
    "a", _ -> {
      let about = [state("to", got(part, "href")), ..states(part)]
      added(itself("link", part, about), before)
    }
    "td", role | "th", role -> {
      let rows = spans(part, "rowspan", "rows", [])
      added(itself(role, part, spans(part, "colspan", "columns", rows)), before)
    }
    "h" <> level, "heading" -> added(itself("heading " <> level, part, []), before)
    "select", role -> {
      let choices = both(states(part), choices(part.children))
      added(Heard(role, part.name, part.name, 0, choices), before)
    }
    "input", role | "textarea", role ->
      added(Heard(role, part.name, part.name, 0, states(part)), before)
    _, role ->
      case marked(part, "hidden"), noticed(role), block(part.tag) {
        True, _, _ -> before
        _, False, False -> goes_on(part, before)
        _, False, True -> flushed(goes_on(part, flushed(before)))
        _, _, _ -> added(itself(role, part, states(part)), before)
      }
  }
}

/// A part with a role and everything in it.
fn itself(role: String, part: Part, about: List(Heard)) -> Heard {
  case says_itself(part.role), marked(part, "aria-label") {
    True, False -> Heard(role, part.name, "", 0, both(about, heard_in(part)))
    // Its name takes the place of the words in it.
    True, True -> Heard(role, part.name, part.name, 0, both(about, unsaid(heard_in(part))))
    _, _ -> Heard(role, part.name, part.name, 0, both(about, heard_in(part)))
  }
}

/// These without their words.
fn unsaid(all: List(Heard)) -> List(Heard) {
  case all {
    [] -> []
    [Heard(role: "text", ..), ..rest] -> unsaid(rest)
    [one, ..rest] -> [Heard(..one, words: "", inside: unsaid(one.inside)), ..unsaid(rest)]
  }
}

fn heard_in(part: Part) -> List(Heard) {
  reversed(flushed(goes_on(part, Hearing([], [], 0))).done, [])
}

fn goes_on(part: Part, before: Hearing) -> Hearing {
  each_heard(part.children, noted_among([part], noted_among(part.children, [])), before)
}

/// Whether a person hears that a part with this role is there. How a word looks in a text is
/// nothing that a screen reader says by itself.
fn noticed(role: String) -> Bool {
  case role {
    "" | "paragraph" | "list" | "sectionheader" | "sectionfooter" -> False
    "strong" | "emphasis" | "code" | "mark" | "subscript" | "superscript" | "time" -> False
    _ -> True
  }
}

fn added(heard: Heard, before: Hearing) -> Hearing {
  let before = flushed(before)
  Hearing(..before, done: [heard, ..before.done])
}

fn more_text(text: String, run: Int, before: Hearing) -> Hearing {
  case text, before.text {
    "", _ -> before
    _, [] -> Hearing(..before, text: [text], run:)
    _, texts -> Hearing(..before, text: [text, ..texts])
  }
}

fn spans(part: Part, attribute: String, role: String, rest: List(Heard)) -> List(Heard) {
  case got(part, attribute) {
    "" -> rest
    count -> [state(role, count), ..rest]
  }
}

/// The controls in a label.
fn ticks(parts: List(Part), rest: List(Part)) -> List(Part) {
  case parts {
    [] -> rest
    [Part(tag: "input", ..) as part, ..more] -> [part, ..ticks(more, rest)]
    [part, ..more] -> ticks(part.children, ticks(more, rest))
  }
}

fn choices(options: List(Part)) -> List(Heard) {
  case options {
    [] -> []
    [one, ..rest] -> [
      Heard("option", one.name, one.name, 0, states(one)),
      ..choices(rest)
    ]
  }
}

/// What a person hears of a part after its name: whether it needs a value or has a wrong one,
/// what it holds, its hint and what is wrong with it.
fn states(part: Part) -> List(Heard) {
  let held = case part.tag, part.role {
    "textarea", _ -> collapsed(join(held_text(part.children)))
    "input", "textbox" | "input", "date" -> collapsed(got(part, "value"))
    "progress", _ -> got(part, "value") <> " of " <> got(part, "max")
    _, _ -> ""
  }
  let rest = case held {
    "" -> notes(part.notes)
    _ -> [Heard("value", held, held, 0, []), ..notes(part.notes)]
  }
  let rest = stated("disabled", marked(part, "disabled"), rest)
  let rest = stated("pressed", got(part, "aria-pressed") == "true", rest)
  let rest = stated("current", marked(part, "aria-current"), rest)
  let rest = stated("chosen", marked(part, "selected"), rest)
  let rest = stated("checked", marked(part, "checked"), rest)
  let rest = stated("wrong", marked(part, "aria-invalid"), rest)
  stated("required", needs(part), rest)
}

/// Chromium does not say it of a select and of a date.
fn needs(part: Part) -> Bool {
  { marked(part, "aria-required") || marked(part, "required") } && part.tag != "select" && part.role != "date"
}

fn stated(role: String, holds: Bool, rest: List(Heard)) -> List(Heard) {
  case holds {
    True -> [state(role, ""), ..rest]
    False -> rest
  }
}

fn notes(all: List(String)) -> List(Heard) {
  case all {
    [] -> []
    [text, ..rest] -> [Heard("text", text, text, 0, []), ..notes(rest)]
  }
}

/// What stands in a textarea.
fn held_text(parts: List(Part)) -> List(String) {
  case parts {
    [] -> []
    [part, ..rest] -> [part.text, ..held_text(rest)]
  }
}

/// The tree as lines: a role and a name in each, one more space inside another part. A case
/// has the same lines.
fn written(page: Part) -> String {
  case lines([spoken(page)], "", False, []) {
    [_, ..rest] -> join(rest)
    [] -> ""
  }
}

/// `named` says that the texts are in the name of the part around them already.
fn lines(all: List(Heard), indent: String, named: Bool, rest: List(String)) -> List(String) {
  case all {
    [] -> rest
    [Heard(role: "text", name:, ..), ..more] if named || name == "" ->
      lines(more, indent, named, rest)
    [Heard(role:, name:, inside:, ..), ..more] -> {
      let rest = lines(more, indent, named, rest)
      let rest = lines(inside, indent <> " ", says_itself(role), rest)
      ["\n", indent, line(role, name), ..rest]
    }
  }
}

fn line(role: String, name: String) -> String {
  case name {
    "" -> role
    _ -> role <> " " <> name
  }
}

/// The page in the text of a host or of `render`, for the judge and the walk of the Kit: the
/// lines, and every part with what the rules of the judge ask of it, each text behind a zero.
/// Nothing in a page holds one.
@internal
pub fn read(html: String) -> Result(#(String, String), Nil) {
  case tree(html) {
    Ok(page) -> Ok(#(written(page), join(listed([page], []))))
    Error(_) -> Error(Nil)
  }
}

fn listed(parts: List(Part), rest: List(String)) -> List(String) {
  case parts {
    [] -> rest
    [part, ..more] -> {
      let rest = listed(part.children, listed(more, rest))
      let rest = [digits(count(part.children, 0)), "\u{0}", ..rest]
      let rest = [digits(count(part.own, 0)), "\u{0}", ..attributes_of(part.own, rest)]
      let needs = case needs(part) {
        True -> "required\u{0}"
        False -> "\u{0}"
      }
      let words = case part.tag {
        "" -> part.text
        "title" | "a" | "button" | "summary" | "figcaption" | "dt" | "dd" | "li" | "td" | "h2" ->
          said_in(part)
        _ -> ""
      }
      let rest = [part.name, "\u{0}", all_of(part.notes), "\u{0}", needs, ..rest]
      [part.tag, "\u{0}", part.role, "\u{0}", words, "\u{0}", ..rest]
    }
  }
}

fn attributes_of(own: List(#(String, String)), rest: List(String)) -> List(String) {
  case own {
    [] -> rest
    [#(name, value), ..more] -> [name, "\u{0}", value, "\u{0}", ..attributes_of(more, rest)]
  }
}

fn all_of(texts: List(String)) -> String {
  case texts {
    [] -> ""
    [text] -> text
    [text, ..rest] -> text <> " " <> all_of(rest)
  }
}

// A case. Its lines are looked for among those of the page.

/// The roles that have a name, and what has a value.
const with_name = [
  "page", "navigation", "complementary", "region", "form", "article", "banner", "contentinfo", "link", "image", "button", "textbox", "date",
  "combobox", "option", "checkbox", "radio", "radiogroup", "group", "summary", "table", "cell",
  "columnheader", "rowheader", "term", "dialog", "progressbar", "to", "value", "language", "address", "columns",
  "rows", "text", "item",
]

const without_name = [
  "main", "figure", "figcaption", "blockquote",
  "terms", "definition", "listitem", "row", "separator", "alert", "status", "required", "wrong",
  "checked", "chosen", "current", "pressed", "disabled",
]

/// A line of a case with those inside it. `line` is how the author wrote it.
type Wanted {
  Wanted(line: String, no: Bool, role: String, name: String, inside: List(Wanted))
}

/// Why a case fails: a word for the Kit, the line, the lines around it, what a person hears
/// there, and how many lines hold before it.
type Miss {
  Miss(why: String, line: String, around: List(String), heard: List(String), held: Int)
}

/// Something heard with its place in the page: the parts that begin before it and before its
/// end, and where its words begin and end in the text of the page.
type Span {
  Span(role: String, name: String, first: Int, last: Int, from: Int, to: Int, inside: List(Span))
}

/// What the Kit tells of a case that fails, and nothing of one that holds.
@internal
pub fn missing(case_: Case) -> List(#(String, String, String, List(String))) {
  let Case(page, lines) = case_
  case tree(render(page)), wanted(lines) {
    _, Error(Miss(why, line, ..)) -> [#(why, line, "", [])]
    Error(_), _ -> []
    Ok(page), Ok(wanted) -> {
      let #(spans, flow) = laid([spoken(page)], Flow([], 0, 0, 0))
      let text = join(reversed(flow.out, []))
      let whole = Span("", "", 0, flow.count, 0, flow.at, spans)
      case holding(wanted, whole, text, [], After(0, 0, "", 0)) {
        Ok(_) -> []
        Error(Miss(why, line, around, heard, _)) -> [
          #(why, line, below(reversed(around, [])), heard),
        ]
      }
    }
  }
}

/// The page of a case, which the judge looks at too.
@internal
pub fn page_of(case_: Case) -> Html {
  case_.page
}

fn missed(why: String, line: String) -> Result(value, Miss) {
  Error(Miss(why, line, [], [], 0))
}

fn wanted(lines: List(String)) -> Result(List(Wanted), Miss) {
  case lines, nested(lines, 0) {
    [], _ -> missed("empty", "")
    _, Ok(#(all, _)) -> Ok(all)
    _, Error(miss) -> Error(miss)
  }
}

/// The lines with this many spaces and what is inside each, and the lines after them.
fn nested(lines: List(String), depth: Int) -> Result(#(List(Wanted), List(String)), Miss) {
  case lines {
    [] -> Ok(#([], []))
    [line, ..rest] ->
      case spaces(line, 0) - depth {
        0 ->
          case word(collapsed(line)) {
            Error(miss) -> Error(miss)
            Ok(one) -> beside(one, nested(rest, depth + 1), depth)
          }
        more if more > 0 -> missed("jump", collapsed(line))
        _ -> Ok(#([], lines))
      }
  }
}

fn beside(
  one: Wanted,
  inside: Result(#(List(Wanted), List(String)), Miss),
  depth: Int,
) -> Result(#(List(Wanted), List(String)), Miss) {
  case inside {
    Error(miss) -> Error(miss)
    Ok(#([inner, ..], _)) if one.role == "text" -> missed("leaf", inner.line)
    Ok(#(inside, rest)) ->
      case nested(rest, depth) {
        Error(miss) -> Error(miss)
        Ok(#(more, rest)) -> Ok(#([Wanted(..one, inside:), ..more], rest))
      }
  }
}

fn spaces(line: String, count: Int) -> Int {
  case line {
    " " <> rest -> spaces(rest, count + 1)
    _ -> count
  }
}

fn word(line: String) -> Result(Wanted, Miss) {
  let #(no, rest) = case line {
    "no " <> rest -> #(True, rest)
    _ -> #(False, line)
  }
  let #(role, name) = parted(rest)
  let #(level, title) = parted(name)
  let #(role, name) = case role {
    "heading" if level == "1" || level == "2" || level == "3" -> #("heading " <> level, title)
    "heading" if level == "4" || level == "5" || level == "6" -> #("heading " <> level, title)
    _ -> #(role, name)
  }
  case role, has(with_name, role), has(without_name, role) {
    "heading " <> _, _, _ -> Ok(Wanted(line, no, role, name, []))
    "text", _, _ if name == "" -> missed("wordless", line)
    _, True, _ -> Ok(Wanted(line, no, role, name, []))
    _, _, True if name == "" -> Ok(Wanted(line, no, role, name, []))
    _, _, True -> missed("nameless", line)
    "heading", _, _ -> missed("level", line)
    _, _, _ -> missed("role", line)
  }
}

/// The first word and the rest.
fn parted(text: String) -> #(String, String) {
  case cut(text, [" "], []) {
    [first, rest] -> #(first, rest)
    _ -> #(text, "")
  }
}

/// The text of the page as it is said, in reverse, how long it is, how many parts have begun
/// and the run of the last text. A zero stands where another run begins.
type Flow {
  Flow(out: List(String), at: Int, count: Int, run: Int)
}

fn laid(all: List(Heard), flow: Flow) -> #(List(Span), Flow) {
  case all {
    [] -> #([], flow)
    [Heard(role:, name:, words:, run:, inside:), ..rest] -> {
      let first = flow.count
      let goes_on = run != 0 && run == flow.run
      let flow = case words, goes_on {
        "", _ -> Flow(..flow, count: first + 1)
        _, True -> Flow([words, ..flow.out], flow.at + size_of(words), first + 1, run)
        _, False ->
          Flow([words, "\u{0}", ..flow.out], flow.at + size_of(words) + 1, first + 1, run)
      }
      let from = flow.at - size_of(words)
      let #(inside, flow) = laid(inside, apart_from(role, flow))
      let flow = apart_from(role, flow)
      let own = Span(role, name, first, flow.count, from, flow.at, inside)
      let #(more, flow) = laid(rest, flow)
      #([own, ..more], flow)
    }
  }
}

/// A button stands in a line of text, and no word goes on from the one into the other.
fn apart_from(role: String, flow: Flow) -> Flow {
  case role {
    "button" -> Flow(..flow, run: 0)
    _ -> flow
  }
}

/// Where the next line of a case has to be heard: after so many parts and so much text, and
/// the line before it, which is the last of so many.
type After {
  After(parts: Int, text: Int, line: String, held: Int)
}

/// Whether these lines are heard in this part, one after the other.
fn holding(
  all: List(Wanted),
  scope: Span,
  text: String,
  around: List(String),
  after: After,
) -> Result(Nil, Miss) {
  let held = after.held + 1
  let miss = fn(why, line, heard) { Error(Miss(why, line, around, heard, after.held)) }
  case all {
    [] -> Ok(Nil)
    [Wanted(no: True, line:, ..) as one, ..rest] ->
      case standing(one, scope, text) {
        [] -> holding(rest, scope, text, around, After(..after, held:))
        [span, ..] -> miss("there", line, some(said_by([span], "", False, []), 8))
      }
    [Wanted(role: "text", name:, line:, ..) as one, ..rest] -> {
      let places = said_places(text, name, scope)
      case next_place(places, after.text, Error(Nil)), places {
        Ok(end), _ -> {
          let after = After(..after, text: end, line:, held:)
          holding(rest, scope, text, around, after)
        }
        _, [] -> miss("absent", line, near(one, scope))
        _, _ -> miss("order", line, [after.line])
      }
    }
    [Wanted(role:, line:, ..) as one, ..rest] ->
      case meant(one, scope, text, around) {
        Error(inner) -> Error(Miss(..inner, held: inner.held + after.held))
        Ok(spans) ->
          case is_about(role), next_span(spans, after, Error(Nil)) {
            True, _ -> holding(rest, scope, text, around, After(..after, held:))
            _, Ok(span) ->
              holding(rest, scope, text, around, After(span.last, span.to, line, held))
            _, Error(_) -> miss("order", line, [after.line])
          }
      }
  }
}

/// What a part is has no place in the order of what is heard.
fn is_about(role: String) -> Bool {
  case role {
    "required" | "wrong" | "checked" | "chosen" | "to" | "value" -> True
    "current" | "pressed" | "disabled" -> True
    "language" | "address" | "columns" | "rows" -> True
    _ -> False
  }
}

/// The end of the first of these places after this one.
fn next_place(
  places: List(#(Int, Int)),
  after: Int,
  best: Result(Int, Nil),
) -> Result(Int, Nil) {
  case places, best {
    [], _ -> best
    [#(from, _), ..rest], _ if from < after -> next_place(rest, after, best)
    [#(_, to), ..rest], Ok(other) if other <= to -> next_place(rest, after, best)
    [#(_, to), ..rest], _ -> next_place(rest, after, Ok(to))
  }
}

/// Where these words are said, and where they are a whole text, also if a link goes on from it
/// without a gap.
fn said_places(text: String, name: String, scope: Span) -> List(#(Int, Int)) {
  both(places(text, name, scope), own_texts(scope.inside, name, []))
}

fn own_texts(spans: List(Span), name: String, rest: List(#(Int, Int))) -> List(#(Int, Int)) {
  case spans {
    [] -> rest
    [span, ..more] -> {
      let rest = own_texts(span.inside, name, own_texts(more, name, rest))
      case span.role == "text" && span.name == name {
        True -> [#(span.from, span.to), ..rest]
        False -> rest
      }
    }
  }
}

/// The part after this place that ends first, so that the next line has the most left.
fn next_span(all: List(Span), after: After, best: Result(Span, Nil)) -> Result(Span, Nil) {
  case all {
    [] -> best
    [span, ..rest] if span.first < after.parts || span.from < after.text ->
      next_span(rest, after, best)
    [span, ..rest] ->
      case best {
        Ok(other) if other.last <= span.last -> next_span(rest, after, best)
        _ -> next_span(rest, after, Ok(span))
      }
  }
}

/// The parts that a line can mean, with everything inside it.
fn meant(
  one: Wanted,
  scope: Span,
  text: String,
  around: List(String),
) -> Result(List(Span), Miss) {
  let around_it = [one.line, ..around]
  case matching(one, scope, text), one {
    [], _ -> Error(Miss("absent", one.line, around, near(one, scope), 0))
    spans, Wanted(inside: [], ..) -> Ok(spans)
    // What is inside it would be about any of them.
    [_, _, ..] as spans, Wanted(role: "item", name:, ..) if name != "" ->
      Error(Miss("several", one.line, around, some(first_names(spans), 8), 0))
    spans, _ -> {
      let #(yes, no) = apart(one.inside, [], [])
      case good(spans, yes, text, around_it, [], Error(Nil)) {
        #([], Ok(miss)) -> Error(miss)
        #(spans, _) ->
          // None of the parts that a line means may have what it says is not there.
          case good(spans, no, text, around_it, [], Error(Nil)) {
            #(_, Ok(miss)) -> Error(miss)
            _ -> Ok(spans)
          }
      }
    }
  }
}

fn apart(all: List(Wanted), yes: List(Wanted), no: List(Wanted)) -> #(List(Wanted), List(Wanted)) {
  case all {
    [] -> #(reversed(yes, []), reversed(no, []))
    [Wanted(no: True, ..) as one, ..rest] -> apart(rest, yes, [one, ..no])
    [one, ..rest] -> apart(rest, [one, ..yes], no)
  }
}

/// The parts in which these lines hold, and what is missing in the one of the others that has
/// the most of them.
fn good(
  spans: List(Span),
  lines: List(Wanted),
  text: String,
  around: List(String),
  found: List(Span),
  miss: Result(Miss, Nil),
) -> #(List(Span), Result(Miss, Nil)) {
  case spans {
    [] -> #(reversed(found, []), miss)
    [span, ..rest] ->
      case holding(lines, span, text, around, After(span.first, span.from, "", 0)), miss {
        Ok(_), _ -> good(rest, lines, text, around, [span, ..found], miss)
        // The part itself is a line that holds.
        Error(own), Ok(other) if other.held > own.held ->
          good(rest, lines, text, around, found, miss)
        Error(own), _ ->
          good(rest, lines, text, around, found, Ok(Miss(..own, held: own.held + 1)))
      }
  }
}

/// The parts for a line that says that nobody hears it.
fn standing(one: Wanted, scope: Span, text: String) -> List(Span) {
  case one.role {
    "text" ->
      case said_places(text, one.name, scope) {
        [] -> []
        [#(from, _), ..] -> [holder(scope, from)]
      }
    _ -> good(matching(one, scope, text), one.inside, text, [], [], Error(Nil)).0
  }
}

/// The innermost part that has the text at this place.
fn holder(span: Span, at: Int) -> Span {
  case find_holder(span.inside, at) {
    Ok(inner) -> holder(inner, at)
    Error(_) -> span
  }
}

fn find_holder(spans: List(Span), at: Int) -> Result(Span, Nil) {
  case spans {
    [] -> Error(Nil)
    [span, ..] if span.from <= at && at < span.to -> Ok(span)
    [_, ..rest] -> find_holder(rest, at)
  }
}

fn matching(one: Wanted, scope: Span, text: String) -> List(Span) {
  case one.role, one.name {
    "item", "" -> items(scope.inside, [])
    "item", name -> {
      let places = places(text, name, scope)
      let all = with_words(items(scope.inside, []), places)
      case exact(all, name) {
        [] -> all
        exact -> exact
      }
    }
    role, name -> alike(scope.inside, role, name, [])
  }
}

fn alike(spans: List(Span), role: String, name: String, rest: List(Span)) -> List(Span) {
  case spans {
    [] -> rest
    [span, ..more] -> {
      let rest = alike(span.inside, role, name, alike(more, role, name, rest))
      case span.role == role && { name == "" || span.name == name } {
        True -> [span, ..rest]
        False -> rest
      }
    }
  }
}

/// The parts of a list or a table, the articles, and each term with its definitions.
fn items(spans: List(Span), rest: List(Span)) -> List(Span) {
  case spans {
    [] -> rest
    [Span(role: "terms", inside:, ..), ..more] -> of_terms(inside, items(more, rest))
    [span, ..more] -> {
      let rest = items(span.inside, items(more, rest))
      case is_item(span.role) {
        True -> [span, ..rest]
        False -> rest
      }
    }
  }
}

fn is_item(role: String) -> Bool {
  role == "listitem" || role == "row" || role == "article" || role == "item"
}

fn of_terms(spans: List(Span), rest: List(Span)) -> List(Span) {
  case spans {
    [] -> rest
    [first, ..more] -> {
      let #(own, more) = until_term(more, [first])
      let last = case own {
        [last, ..] -> last
        [] -> first
      }
      let inside = reversed(own, [])
      let one = Span("item", "", first.first, last.last, first.from, last.to, inside)
      [one, ..items(inside, of_terms(more, rest))]
    }
  }
}

/// The parts before the next term that comes after a definition, in reverse.
fn until_term(spans: List(Span), own: List(Span)) -> #(List(Span), List(Span)) {
  case spans, own {
    [Span(role: "term", ..), ..], [Span(role: "definition", ..), ..] -> #(own, spans)
    [span, ..rest], _ -> until_term(rest, [span, ..own])
    [], _ -> #(own, [])
  }
}

/// The items that have one of these places and no item inside them that has it.
fn with_words(all: List(Span), places: List(#(Int, Int))) -> List(Span) {
  case all {
    [] -> []
    [span, ..rest] ->
      case own_place(places, span, items(span.inside, [])) {
        True -> [span, ..with_words(rest, places)]
        False -> with_words(rest, places)
      }
  }
}

fn own_place(places: List(#(Int, Int)), span: Span, inner: List(Span)) -> Bool {
  case places {
    [] -> False
    [#(from, to), ..rest] ->
      span.from <= from && to <= span.to && !any_holds(inner, from) || own_place(rest, span, inner)
  }
}

fn any_holds(spans: List(Span), at: Int) -> Bool {
  case find_holder(spans, at) {
    Ok(_) -> True
    Error(_) -> False
  }
}

/// The items in which these words are all of a name or of a text.
fn exact(all: List(Span), name: String) -> List(Span) {
  case all {
    [] -> []
    [span, ..rest] ->
      case says(span.inside, name) {
        True -> [span, ..exact(rest, name)]
        False -> exact(rest, name)
      }
  }
}

fn says(spans: List(Span), name: String) -> Bool {
  case spans {
    [] -> False
    [span, ..rest] ->
      !is_item(span.role) && { span.name == name || says(span.inside, name) } || says(rest, name)
  }
}

/// Where these whole words are said in a part. More than a gap never stands between them.
fn places(text: String, name: String, scope: Span) -> List(#(Int, Int)) {
  let pattern = join([word_starts, all_quoted(cut(name, [" "], [Global])), word_ends])
  case search_all(slice(text, scope.from, scope.to - scope.from), pattern, [Unicode, Ucp, Global]) {
    Match(all) -> shifted(all, scope.from)
    Nomatch -> []
  }
}

/// 4 is no word of 4.50, of 14 or of -4.
const word_starts = "(?:(?=\\W)|(?=\\D)\\b|(?=\\d)\\b(?<![-−]|\\d[.,:/]))"

const word_ends = "(?:(?<=\\W)|\\b)(?![.,:/]\\d)"

fn all_quoted(words: List(String)) -> String {
  case words {
    [] -> ""
    [word] -> as_it_stands(word)
    [word, ..rest] -> as_it_stands(word) <> "[ \\n\\t\\r\\f]+" <> all_quoted(rest)
  }
}

fn as_it_stands(word: String) -> String {
  join(["\\Q", replace(word, ["\\E"], fn(_) { "\\E\\\\E\\Q" }, [Global]), "\\E"])
}

fn shifted(all: List(List(#(Int, Int))), by: Int) -> List(#(Int, Int)) {
  case all {
    [[#(from, size), ..], ..rest] -> [#(from + by, from + by + size), ..shifted(rest, by)]
    _ -> []
  }
}

/// What a person hears in place of a line that is not there: the parts with its role or its
/// name, or for a text those that share a word with it. Without any it is all that a small
/// part has.
fn near(one: Wanted, scope: Span) -> List(String) {
  let like = case one.role {
    "item" -> first_names(items(scope.inside, []))
    "text" -> sharing(scope.inside, long_words(cut(one.name, [" "], [Global])), [])
    role -> with_role(scope.inside, role, one.name, [])
  }
  case some(like, 8) {
    [] -> {
      let all = said_by(scope.inside, "", False, [])
      case count(all, 0) > 12 {
        True -> []
        False -> all
      }
    }
    like -> like
  }
}

fn with_role(spans: List(Span), role: String, name: String, rest: List(String)) -> List(String) {
  case spans {
    [] -> rest
    [span, ..more] -> {
      let rest = with_role(span.inside, role, name, with_role(more, role, name, rest))
      case span.role == role || name != "" && span.name == name {
        True -> [line(span.role, span.name), ..rest]
        False -> rest
      }
    }
  }
}

fn long_words(words: List(String)) -> List(String) {
  case words {
    [] -> []
    [word, ..rest] ->
      case size_of(word) > 3 {
        True -> [as_it_stands(word), ..long_words(rest)]
        False -> long_words(rest)
      }
  }
}

fn sharing(spans: List(Span), words: List(String), rest: List(String)) -> List(String) {
  case spans, words {
    [], _ | _, [] -> rest
    [span, ..more], [first, ..others] -> {
      let rest = sharing(more, words, rest)
      let rest = case says_itself(span.role) {
        True -> rest
        False -> sharing(span.inside, words, rest)
      }
      let pattern = join(["\\b(?:", first, ..either(others)])
      case span.name != "" && search(span.name, pattern, [Unicode, Ucp, Caseless]) != Nomatch {
        True -> [line(span.role, span.name), ..rest]
        False -> rest
      }
    }
  }
}

fn either(words: List(String)) -> List(String) {
  case words {
    [] -> [")\\b"]
    [word, ..rest] -> ["|", word, ..either(rest)]
  }
}

/// These items by the first thing that each says.
fn first_names(spans: List(Span)) -> List(String) {
  case spans {
    [] -> []
    [span, ..rest] ->
      case names(span.inside) {
        [name, ..] -> [line("item", name), ..first_names(rest)]
        [] -> first_names(rest)
      }
  }
}

fn names(spans: List(Span)) -> List(String) {
  case spans {
    [] -> []
    [Span(name: "", inside:, ..), ..rest] ->
      case names(inside) {
        [] -> names(rest)
        found -> found
      }
    [span, ..] -> [span.name]
  }
}

/// The lines of these parts and of what is in them, as `lines` writes them.
fn said_by(spans: List(Span), indent: String, named: Bool, rest: List(String)) -> List(String) {
  case spans {
    [] -> rest
    [Span(role: "text", name:, ..), ..more] if named || name == "" ->
      said_by(more, indent, named, rest)
    [Span(role:, name:, inside:, ..), ..more] -> {
      let rest = said_by(more, indent, named, rest)
      let rest = said_by(inside, indent <> " ", says_itself(role), rest)
      [indent <> line(role, name), ..rest]
    }
  }
}

fn some(lines: List(String), count: Int) -> List(String) {
  case lines {
    [line, ..rest] if count > 0 && line != "" -> [line, ..some(rest, count - 1)]
    [_, ..rest] if count > 0 -> some(rest, count)
    _ -> []
  }
}

fn below(lines: List(String)) -> String {
  case lines {
    [] -> ""
    [line] -> line
    [line, ..rest] -> line <> "\n" <> below(rest)
  }
}

/// One space for each gap, as a browser shows a text.
fn collapsed(text: String) -> String {
  all_of(cut(text, [" ", "\n", "\t", "\r", "\f"], [Global, TrimAll]))
}

fn started_late(text: String) -> String {
  case text {
    " " <> rest | "\n" <> rest | "\t" <> rest | "\r" <> rest | "\f" <> rest -> started_late(rest)
    _ -> text
  }
}

fn ended_early(text: String) -> String {
  let size = size_of(text) - 1
  case size >= 0 && blank(slice(text, size, 1)) {
    True -> ended_early(slice(text, 0, size))
    False -> text
  }
}

fn count(all: List(a), so_far: Int) -> Int {
  case all {
    [] -> so_far
    [_, ..rest] -> count(rest, so_far + 1)
  }
}

@external(erlang, "lists", "reverse")
fn reversed(all: List(a), rest: List(a)) -> List(a)

@external(erlang, "binary", "split")
fn cut(text: String, at: List(String), options: List(Option)) -> List(String)

@external(erlang, "erlang", "byte_size")
fn size_of(text: String) -> Int

@external(erlang, "binary", "part")
fn slice(text: String, from: Int, size: Int) -> String

@external(erlang, "maps", "from_list")
fn index(all: List(#(Key, Result(Part, Nil)))) -> Index

@external(erlang, "maps", "get")
fn find(key: Key, index: Index, otherwise: Result(Part, Nil)) -> Result(Part, Nil)

@external(erlang, "re", "run")
fn search_all(text: String, pattern: String, options: List(Option)) -> Found(List(List(#(Int, Int))))
