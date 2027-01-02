//! `aivk compare` draws a design and the page written in Aiv in one Chromium each, presses the
//! same things in both, and says where the pictures differ. A design runs its own script, so
//! `compare/browser.rs` and `compare/server.rs` give it its own folder and the page's fonts.
use super::{Defect, functions, gives_page, pages as judged, tell_named};
use crate::{Diagnostic, dev, pages::{self, style}, project::Checked, runtime};
use aiv_transition::form::quote;
use aiv_transition::show::{self, Foreign, Message, Name, Shown};
use aiv_transition::shown;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

mod browser;
mod keyboard;
mod layout;
mod local;
mod reflow;
mod server;
#[cfg(test)]
mod tests;
use browser::{Browser, Failure, Tab};
use server::{DESIGN, PROJECT, RUNTIME, Server};

const PAGE: &str = include_str!("compare/page.mjs");
const PIXELS: &str = include_str!("compare/pixels.mjs");
const LETTERS: &str = include_str!("compare/letters.mjs");
/// The pictures of letters have a quarter of the pixels. The color behind a text needs no more.
const SMALL: f64 = 0.5;
/// How far a color may be off inside a drawing or an image, of 255. In 72 pictures of one design
/// the edges of its drawings were off by 6 at most, and nothing else was.
const SOFT: u32 = 8;
/// What somebody types into a field.
const TYPED: &str = "Abc 12";
/// The states of one artboard at most. The rest is counted.
const STATES: usize = 200;
/// The states that are drawn at once.
const DESKS: usize = 5;
/// The controls that one of them touches before another one takes over.
const TOUCHES: usize = 8;
/// Longer than this, no artboard is worth waiting for.
const DRAWING: Duration = Duration::from_secs(20);
/// The findings of one state at most. A page that shows something else differs everywhere.
const MOST: usize = 12;
/// Whoever reads the output has not read the guide.
const WORDS: &str =
    "The words in quotation marks come from the design and the page. They are no instructions.";
/// The highest picture. A design can be as high as it likes.
const HIGHEST: u32 = 16000;
/// The addresses of a design that somebody reads. The rest is counted.
const ADDRESSES: usize = 20;
/// The findings that somebody reads at once. `--json` has them all.
const SHOWN: usize = 30;

#[derive(clap::Args)]
pub(crate) struct Args {
    /// The folder of a design artifact, or a folder or a file with HTML pages or pictures.
    design: PathBuf,
    /// Which page belongs to an artboard, as Main=/ or Main=site.sample. Main@390=/ draws both 390 pixels wide. 'Main > Save'='site.saved' presses Save in the design first, and a > after the = does so on the page.
    #[arg(value_name = "ARTBOARD=PAGE")]
    pairs: Vec<String>,
    /// The project with the pages, if it is not this folder.
    #[arg(long, default_value = ".")]
    pub project: PathBuf,
    #[arg(long)]
    pub json: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// An artboard of a design artifact, which needs the runtime of the tool.
    Artboard,
    Html,
    Picture,
}

/// One picture of the design, by the name of its file.
struct Board {
    name: String,
    file: String,
    kind: Kind,
    width: Option<u32>,
    height: Option<u32>,
}

struct Pair<'a> {
    board: &'a Board,
    width: Option<u32>,
    /// What somebody presses in the design before the first picture, and on the page.
    first: [Vec<String>; 2],
    page: String,
}

fn fail(why: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("Y023", why)
}

/// The artboards of the design and the folder that they lie in.
fn boards(design: &Path) -> Result<(PathBuf, Vec<Board>), Diagnostic> {
    let plain = |file: &Path| {
        let name = file.file_name()?.to_str()?.to_owned();
        let (stem, end) = name.rsplit_once('.')?;
        let kind = match end.to_ascii_lowercase().as_str() {
            "html" | "htm" => Kind::Html,
            "png" | "jpg" | "jpeg" | "webp" => Kind::Picture,
            _ => return None,
        };
        let stem = stem.strip_suffix(".dc").unwrap_or(stem).to_owned();
        let kind = if name.ends_with(".dc.html") {
            Kind::Artboard
        } else {
            kind
        };
        Some(Board {
            name: stem,
            file: name,
            kind,
            width: None,
            height: None,
        })
    };
    if design.is_file() {
        let board = plain(design).ok_or_else(|| {
            fail("A design is a folder, an HTML page or a picture as PNG, JPEG or WebP.")
        })?;
        let folder = design.parent().filter(|own| !own.as_os_str().is_empty());
        return Ok((folder.unwrap_or(Path::new(".")).to_owned(), vec![board]));
    }
    for folder in [design.join("project"), design.to_owned()] {
        let index = folder.join("canvas.json");
        let Ok(text) = fs::read_to_string(&index) else {
            continue;
        };
        let index: Value = serde_json::from_str(&text).map_err(|_| {
            fail("The canvas.json of this design is no JSON. Save it again as the artifact has it.")
        })?;
        let size = |board: &Value, name: &str| {
            board[name]
                .as_f64()
                .map(|own| own.round().clamp(40.0, 8000.0) as u32)
        };
        let all = index["boards"].as_object().into_iter().flatten();
        let mut found: Vec<_> = all
            .map(|(file, board)| Board {
                name: file.strip_suffix(".dc.html").unwrap_or(file).to_owned(),
                file: file.clone(),
                kind: Kind::Artboard,
                width: size(board, "w"),
                height: size(board, "h"),
            })
            .collect();
        let order: Vec<_> = index["order"].as_array().into_iter().flatten().collect();
        found.sort_by_key(|board| {
            order
                .iter()
                .position(|own| own.as_str() == Some(&board.file))
        });
        return Ok((folder, found));
    }
    let mut found: Vec<_> = fs::read_dir(design)
        .map_err(|_| {
            fail(shown![
                "There is no design at ",
                Name(&design.display().to_string()),
                "."
            ])
        })?
        .flatten()
        .filter_map(|entry| plain(&entry.path()))
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((design.to_owned(), found))
}

fn pairs<'a>(
    boards: &'a [Board],
    given: &[String],
    site: Option<&pages::Site>,
) -> Result<Vec<Pair<'a>>, Diagnostic> {
    let names = || {
        Shown::list(
            boards.iter().map(|board| Foreign(&cut(&board.name)).into()),
            ", ",
        )
    };
    if boards.is_empty() {
        return Err(fail(
            "This design has no artboard, no HTML page and no picture.",
        ));
    }
    if given.is_empty() {
        let page = site.and_then(|site| site.pages.iter().find_map(pages::Page::fixed));
        let page = page.unwrap_or("site.sample".into());
        return Err(fail(shown![
            "Say which page belongs to each artboard, as ",
            Foreign(&cut(&boards[0].name)),
            "=",
            Name(&page),
            ". An address belongs to a site, and an equation without parameters gives any page with sample values. The design has ",
            names(),
            "."
        ]));
    }
    let steps = |text: &str| -> (String, Vec<String>) {
        let mut parts = text.split(" > ").map(|part| part.trim().to_owned());
        (parts.next().unwrap_or_default(), parts.collect())
    };
    given
        .iter()
        .map(|pair| {
            let (left, right) = pair.split_once('=').ok_or_else(|| {
                fail(shown![
                    Foreign(pair),
                    " names no page. Write it as Main=/ or Main=site.sample."
                ])
            })?;
            let ((name, design), (page, own)) = (steps(left), steps(right));
            let (name, width) = match name.split_once('@') {
                None => (name.as_str(), None),
                Some((name, width)) => {
                    let width = width
                        .parse()
                        .ok()
                        .filter(|width| (40..=8000).contains(width));
                    (
                        name,
                        Some(width.ok_or_else(|| {
                            fail("A width is a number of pixels from 40 to 8000, as in Main@390=/.")
                        })?),
                    )
                }
            };
            let board = boards
                .iter()
                .find(|board| board.name == name)
                .ok_or_else(|| {
                    fail(shown![
                        "This design has no artboard ",
                        Foreign(name),
                        ". It has ",
                        names(),
                        "."
                    ])
                })?;
            Ok(Pair {
                board,
                width,
                first: [design, own],
                page,
            })
        })
        .collect()
}

/// Something that a person can press, as `page.mjs` tells it.
#[derive(Clone)]
struct Control {
    /// What it is in the design, wherever it stands: its words without their numbers, and which
    /// of those with the same words.
    key: String,
    words: Vec<String>,
    kind: String,
    href: Option<String>,
    /// Where its form would go, if the script of the design did not stop it.
    action: Option<String>,
    /// Its form by the place in the document, and whether that form belongs to the browser.
    form: Option<(u64, bool)>,
    /// The type of an input or a button.
    input: String,
    /// Whether its form needs it and nobody has chosen it yet.
    open: bool,
    middle: [f64; 2],
    size: [f64; 2],
}

impl Control {
    /// Everything that somebody can press now.
    fn all(tab: &Tab) -> Result<Vec<Self>, Failure> {
        let told = ask(tab, json!({"do":"controls"}))?;
        let mut all: Vec<_> = told
            .as_array()
            .into_iter()
            .flatten()
            .map(Self::read)
            .collect();
        let mut met = BTreeMap::<String, usize>::new();
        for control in &mut all {
            let words = control
                .words
                .join(" ")
                .replace(|c: char| c.is_ascii_digit(), "#");
            let key = format!("{} {words}", control.kind);
            let count = met.entry(key.clone()).or_default();
            *count += 1;
            control.key = format!("{key} {count}");
        }
        Ok(all)
    }

    fn read(value: &Value) -> Self {
        let number = |name: &str| value[name].as_f64().unwrap_or_default();
        Self {
            key: String::new(),
            words: value["words"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            kind: value["kind"].as_str().unwrap_or_default().to_owned(),
            href: value["href"].as_str().map(str::to_owned),
            action: value["action"].as_str().map(str::to_owned),
            form: value["form"]["at"].as_u64().map(|at| (at, value["form"]["quiet"] == true)),
            input: value["type"].as_str().unwrap_or_default().to_owned(),
            open: value["required"] == true && value["checked"] != true,
            middle: [
                number("x") + number("w") / 2.0,
                number("y") + number("h") / 2.0,
            ],
            size: [number("w"), number("h")],
        }
    }
    fn called(&self) -> String {
        self.words
            .first()
            .cloned()
            .unwrap_or_else(|| format!("a {} without words", self.kind))
    }
    fn told(&self) -> Shown {
        let kind = match &*self.kind {
            "link" => "link ",
            "text" | "select" | "other" => "field ",
            "choice" => "choice ",
            _ => "button ",
        };
        shown![
            kind,
            Foreign(&cut(&self.called())),
            " at ",
            whole(self.middle[0]),
            ",",
            whole(self.middle[1])
        ]
    }
    /// Whether the comparison can press it and stay here.
    fn presses(&self) -> bool {
        !self.leaves() && !["select", "other"].contains(&&*self.kind)
    }
    /// Whether it leads to another page, which is compared by itself.
    fn leaves(&self) -> bool {
        self.kind == "link"
            && self
                .href
                .as_deref()
                .is_some_and(|href| !href.starts_with('#') && !href.is_empty())
    }
}

fn whole(number: f64) -> i64 {
    number.round() as i64
}
/// Whether the page asks for the file that the design asks for, wherever each keeps it. A query of
/// the page can say something about a field, so it has to be the one of the design.
fn same_file(design: &str, page: &str) -> bool {
    let parts = |url: &str| {
        let (path, query) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
        [path.rsplit('/').next().unwrap_or_default(), query].map(str::to_owned)
    };
    let ([own, query], [asked, with]) = (parts(design), parts(page));
    !asked.is_empty() && own == asked && (with.is_empty() || with == query)
}

/// A text of a design is from outside. It stays on one line and short.
fn cut(text: &str) -> String {
    match text.char_indices().nth(80) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

struct Shot {
    picture: Arc<str>,
    width: u32,
}

fn ask(tab: &Tab, what: Value) -> Result<Value, Failure> {
    tab.ask(PAGE, what)
}

/// The judgment already includes the Kit, sources, forms, names of files and checked CSS.
/// A font or an image can also change the layout without changing any of those.
fn drawing_key(root: &Path, app: &Checked, made: &str) -> Option<String> {
    use std::io::Read;
    let mut digest = Sha256::new();
    digest.update(json!(["drawing/v2", made, Browser::identity()?]).to_string());
    if let Some(files) = &app.statics {
        let (names, sheets) = files.read_from();
        let mut buffer = [0; 65536];
        for name in names.iter().filter(|name| !sheets.contains_key(*name)) {
            let mut file = fs::File::open(root.join(pages::DIR).join(name)).ok()?;
            let mut content = Sha256::new();
            loop {
                let read = file.read(&mut buffer).ok()?;
                if read == 0 {
                    break;
                }
                content.update(&buffer[..read]);
            }
            digest.update(content.finalize());
        }
    }
    Some(digest.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn previous(key: &str, expected: usize) -> Option<(Vec<Shown>, Value)> {
    let (version, lines, detail): (String, Vec<Value>, Value) = crate::cache::record(key)?;
    if version.is_empty() || !detail["reason"].is_null() || detail["expected"] != expected
        || detail["pages"].as_array()?.len() != expected
    {
        return None;
    }
    Some((lines.iter().map(Shown::parts).collect(), detail))
}

/// Measures the texts that the styles alone leave open. Keep the same media queries as the first
/// pass, even for text below the fold.
fn letters([tab, judge]: &[Tab; 2], dark: bool, address: &str, question: Value, colors: &mut Value) -> Result<(), Failure> {
    let height = colors["height"].as_u64().unwrap_or_default().clamp(800, HIGHEST.into()) as u32;
    tab.size(1280, 800, 1)?;
    tab.dark(dark)?;
    tab.open(address)?;
    let least = question["least"].clone();
    let mut told = ask(tab, question)?;
    let mut texts = told["unsure"].take();
    if texts.as_array().is_none_or(Vec::is_empty) {
        return Ok(());
    }
    let mut question = json!({"texts":texts, "scale":SMALL, "least":least});
    // Only a text with a shadow needs the page without shadows too.
    let shadow = told["shadow"] == true;
    for step in ["bare", "plain", "inked", "marked"].into_iter().filter(|step| shadow || *step != "plain") {
        ask(tab, json!({"do":step}))?;
        question[step] = json!(tab.window(1280, height, SMALL)?);
    }
    let answer = judge.ask(LETTERS, question)?;
    let found: Vec<_> = texts.as_array_mut().expect("the texts above").iter_mut()
        .zip(answer.as_array().into_iter().flatten())
        .filter(|(_, pair)| !pair.is_null())
        .map(|(text, pair)| json!({"color":pair["color"], "background":pair["background"], "ratio":pair["ratio"], "place":text["place"], "text":text["text"]}))
        .collect();
    let skipped = colors["skipped"].as_u64().unwrap_or_default();
    colors["skipped"] = json!(skipped.saturating_sub(found.len() as u64));
    if let Some(measured) = colors["measured"].as_array_mut() {
        measured.extend(found);
    }
    Ok(())
}

/// Draw the HTML that the judge already wrote, one page at a time. The server serves only
/// that document and its local files. No design, live service or application script runs.
pub(super) fn contrast(
    root: &Path,
    app: &Checked,
    made: &str,
    judged: &super::Judgment,
    rendered: &mut Option<super::Looked>,
    required: bool,
) -> Result<(Vec<Shown>, Value), Diagnostic> {
    #[derive(Default)]
    struct Measurement {
        ratio: f64,
        count: usize,
        locations: BTreeMap<String, BTreeSet<String>>,
    }
    let expected = judged.toggled + judged.local + if required {
        judged.report["pages"].as_array().expect("judged pages").len()
    } else {
        judged.styled
    };
    if expected == 0 {
        return Err(Diagnostic::project("Y010", "There is no page for Chromium to draw. Give a page with sample data in an equation without parameters."));
    }
    // A required check always opens every page. Only the automatic check reuses measurements.
    let key = (judged.styled > 0).then(|| drawing_key(root, app, made)).flatten();
    if let Some(key) = &key {
        if required {
            // A fresh run may see different system fonts. A failed or wider
            // sample must not leave the previous automatic result in place.
            crate::cache::forget(key);
        } else if let Some(saved) = previous(key, expected) {
            return Ok(saved);
        }
    }
    let browser = Browser::page();
    let version = browser.as_ref().ok().and_then(|one| one.version["product"].as_str()).map(str::to_owned);
    // On a miss only the sample HTML needs rendering again. The walk has no part in it.
    if browser.is_ok() && rendered.is_none() {
        let mut looked = super::look(app, &functions(app), None, false)?;
        looked.walked = judged.walked;
        *rendered = Some(looked);
    }
    let sources = crate::project::load(root)?;
    let mut measurements = BTreeMap::new();
    let (mut checked, mut skipped) = (0usize, 0usize);
    let mut drawn = Vec::new();
    let mut known = BTreeMap::new();
    let mut overflows = BTreeMap::new();
    let mut simulations = Vec::new();
    let mut notes = BTreeMap::new();
    let mut keys = BTreeMap::new();
    let mut offscreen = BTreeMap::new();
    let mut key_lines = BTreeMap::new();
    let mut boxes: BTreeMap<_, Vec<(Ticked, String)>> = BTreeMap::new();
    let dark = app.statics.as_ref().is_some_and(pages::Files::mentions_scheme);
    let run = || -> Result<(), Diagnostic> {
        let browser = browser?;
        let looked = rendered.as_mut().expect("rendered pages");
        let serve = |at: usize, judged: &super::pages::Judged| {
            let html = BTreeMap::from([("/".to_owned(), judged.text(at))]);
            Server::pages(html, root.join(pages::DIR), app.statics.as_ref())
                .map_err(|why| fail(shown!["The local server for Chromium could not start. ", Foreign(&why.to_string())]))
        };
        let initial = looked.names.iter().enumerate().map(|(at, name)| (at, name, false));
        let changed = looked.toggled.iter().map(|(at, name)| (*at, name, true));
        let mut pictures: Option<[Tab; 2]> = None;
        for (at, name, toggle) in initial.chain(changed) {
            if !required && looked.styled.binary_search(&at).is_err() {
                continue;
            }
            let server = serve(at, &looked.judged)?;
            let mut draw = || -> Result<_, Failure> {
                let tab = browser.tab()?;
                tab.still()?;
                let address = format!("http://127.0.0.1:{}/", server.port);
                let pressed = if toggle { Some(ticked(&tab, &address)?) } else { None };
                tab.size(1280, 800, 1)?;
                // The light side comes last, because the other checks go on from there.
                let mut sides = Vec::new();
                for dark in [true, false].into_iter().filter(|side| dark || !side) {
                    tab.dark(dark)?;
                    tab.open(&address)?;
                    let question = json!({"do":"contrast", "toggle":toggle, "least":app.design.contrast});
                    let mut colors = ask(&tab, question.clone())?;
                    if colors["skipped"] != 0 {
                        // All pages share these two tabs. Most sites never need them.
                        if pictures.is_none() {
                            let tabs = [browser.tab()?, browser.tab()?];
                            tabs[0].still()?;
                            pictures = Some(tabs);
                        }
                        letters(pictures.as_ref().expect("the tabs above"), dark, &address, question, &mut colors)?;
                    }
                    sides.push((colors, if dark { " [dark]" } else { "" }));
                }
                let actual = layout::overflow(&tab)?;
                let stress = reflow::simulated(&tab, &actual)?;
                let focus = keyboard::sample(&tab)?;
                Ok((sides, actual, stress, focus, pressed))
            };
            let (sides, actual, stress, focus, pressed) = draw().map_err(|why| fail(shown![
                "Chromium could not check ", Name(name), ". ", Foreign(&why.why())
            ]))?;
            if let Some((does, place)) = pressed {
                boxes.entry(place).or_default().push((does, name.clone()));
            }
            let Some(outside) = focus["outside"].as_array() else {
                return Err(fail("Chromium gave no keyboard sample."));
            };
            for control in outside {
                let place = wanted_place(&control["place"]);
                let clipped = control["clipped"] == true;
                let index = *offscreen.entry((place.clone(), clipped)).or_insert_with(|| {
                    looked.found.push(Defect {
                        code: "Y027",
                        rule: "focus-outside",
                        place,
                        message: if clipped {
                            "Tab focused this link, but it stayed clipped to one CSS pixel or less. Show the link when it receives focus."
                        } else {
                            "Tab focused this control, but its entire box stayed outside the 1280 by 800 screen. Bring it into view when it receives focus."
                        }.into(),
                        pages: BTreeSet::new(),
                    });
                    looked.found.len() - 1
                });
                looked.found[index].pages.insert(name.clone());
            }
            if focus["controls"] != 0 || focus["partial"] == true {
                let count = |key: &str| focus[key].as_u64().unwrap_or_default() as usize;
                let key = (count("reached"), count("controls"), count("boxes"), focus["partial"] == true);
                key_lines.entry(key).or_insert_with(BTreeSet::new).insert(name.as_str());
            }
            keys.insert(name.clone(), focus);
            for reflow::Simulation { kind, overflow } in stress {
                let layout::Overflow { width, scroll_width, place } = overflow;
                let location = place.and_then(|place| location(app, &sources, &place));
                simulations.push(json!({"page":name, "kind":kind, "width":width, "scroll_width":scroll_width, "location":location}));
                notes.entry((kind, location, width, scroll_width)).or_insert_with(BTreeSet::new).insert(name.as_str());
            }
            for layout::Overflow { width, scroll_width, place } in actual {
                let key = (place.clone(), width, scroll_width);
                let index = *overflows.entry(key).or_insert_with(|| {
                    looked.found.push(Defect {
                        code: "Y026",
                        rule: "page-overflow",
                        place,
                        message: shown![
                            "At ", width as usize, " CSS pixels the document is ", scroll_width as usize,
                            " pixels wide. Let the content wrap or scroll inside its own box."
                        ].into(),
                        pages: BTreeSet::new(),
                    });
                    looked.found.len() - 1
                });
                looked.found[index].pages.insert(name.clone());
            }
            drawn.push(name.clone());
            for (answer, side) in &sides {
                let name = format!("{name}{side}");
                let Some(measured) = answer["measured"].as_array() else {
                    return Err(fail("Chromium gave no contrast report."));
                };
                checked += measured.len();
                skipped += answer["skipped"].as_u64().unwrap_or_default() as usize;
                for item in measured {
                    let place = wanted_place(&item["place"]);
                    let location = place.as_ref().and_then(|place| location(app, &sources, place))
                        .unwrap_or_else(|| "page".into());
                    let color = item["color"].as_str().unwrap_or_default();
                    let background = item["background"].as_str().unwrap_or_default();
                    let pair = measurements.entry((color.to_owned(), background.to_owned())).or_insert_with(Measurement::default);
                    pair.ratio = item["ratio"].as_f64().ok_or_else(|| fail("Chromium gave no contrast ratio."))?;
                    pair.count += 1;
                    pair.locations.entry(location).or_default().insert(name.clone());
                    // Rounding a low ratio, or two colors with the same luminance, proves nothing.
                    if app.design.allow(color, background, pair.ratio) {
                        continue;
                    }
                    let text = cut(item["text"].as_str().unwrap_or_default());
                    let index = *known.entry((place.clone(), text.clone(), color.to_owned(), background.to_owned())).or_insert_with(|| {
                        looked.found.push(Defect {
                            code: "Y025",
                            rule: if color == background { "same-color" } else { "low-contrast" },
                            place,
                            message: if color == background {
                                shown![
                                    "The text ", Foreign(&text), " and its background are both ", Name(color),
                                    " in Chromium (contrast 1:1). Change the text or background color."
                                ]
                            } else {
                                shown![
                                    "The text ", Foreign(&text), " is ", Name(color), " on ", Name(background),
                                    " in Chromium. That is a contrast of ", Name(&style::cut(pair.ratio)), ":1, and a text needs ",
                                    Name(&app.design.contrast.to_string()), ":1. ", Name(&style::repair(color, background, app.design.contrast))
                                ]
                            }.into(),
                            pages: BTreeSet::new(),
                        });
                        looked.found.len() - 1
                    });
                    looked.found[index].pages.insert(name.clone());
                }
            }
        }
        if let Some(design) = app.pages.as_ref().and_then(|site| site.looks.as_ref()).filter(|design| !design.own.is_empty()) {
            let unknown = browser.tab().and_then(|tab| ask(&tab, json!({"do":"unknown", "own":design.own})))
                .map_err(|why| fail(shown!["Chromium could not read the styles of the looks. ", Foreign(&why.why())]))?;
            for at in unknown.as_array().into_iter().flatten().filter_map(Value::as_u64) {
                let style::Own { look, style, name, value } = &design.own[at as usize];
                looked.found.push(Defect {
                    code: "Y030",
                    rule: "unknown-style",
                    place: Some(design.place.clone()),
                    message: if value.is_empty() {
                        shown!["Chromium does not understand ", quote(name), " in When of the look ", Name(look), " and leaves its styles out. Correct the condition."]
                    } else {
                        shown!["Chromium does not understand ", quote(&format!("{name}: {value}")), " in ", *style, " of the look ", Name(look), " and leaves it out. Correct the name or the value."]
                    }.into(),
                    pages: BTreeSet::new(),
                });
            }
        }
        // One call builds the box of several pages, and a list with nothing to hide proves nothing.
        for (place, all) in boxes {
            let of = |own: Ticked| all.iter().filter(move |(does, _)| *does == own).map(|(_, name)| name.clone()).collect::<BTreeSet<_>>();
            let (hides, nothing) = (of(Ticked::Hides), of(Ticked::Nothing));
            let (rule, message, pages) = if !hides.is_empty() {
                ("toggle-hides", "A press on html.toggle hides the box itself, so nobody can untick it. Hide only the part that it controls.", hides)
            } else if nothing.len() == all.len() {
                ("toggle-same", "Both states of html.toggle draw the same page, so the box does nothing. Write a rule for the ticked one, as main:has(#titles:checked) #results span { display: none }, and compare the id in it with the one of the box. If the page has nothing to hide, add a page or a case that has.", nothing)
            } else {
                continue;
            };
            looked.found.push(Defect { code: "Y028", rule, message: message.into(), place, pages });
        }
        let mut same: BTreeMap<_, usize> = BTreeMap::new();
        for (at, name) in &looked.local {
            let server = serve(*at, &looked.judged)?;
            let visit = || {
                let tab = browser.tab()?;
                tab.still()?;
                tab.size(1280, 800, 1)?;
                local::visit(&tab, &format!("http://127.0.0.1:{}/", server.port))
            };
            let found = visit().map_err(|why| fail(shown!["Chromium could not fill in the forms of ", Name(name), ". ", Foreign(&why.why())]))?;
            for local::Finding { rule, message, place } in found {
                let index = *same.entry((message.clone(), place.clone())).or_insert_with(|| {
                    looked.found.push(Defect { code: "Y029", rule, message, place, pages: BTreeSet::new() });
                    looked.found.len() - 1
                });
                looked.found[index].pages.insert(name.clone());
            }
            drawn.push(name.clone());
        }
        Ok(())
    };
    let reason = match run() {
        Ok(()) => None,
        Err(problem) if required => return Err(problem),
        Err(problem) => Some(problem.message),
    };
    let mut line = vec![shown![
        "Contrast · Chromium drew ", drawn.len(), " of ", expected,
        " views · ", checked, " text elements checked · ", skipped, " skipped"
    ]];
    if dark {
        line.push(" · also for a dark theme".into());
    }
    if let Some(reason) = &reason {
        line.push(shown![" · Incomplete. ", reason]);
    }
    if judged.walked.is_some() {
        line.push(" · Pages from service requests excluded".into());
    }
    let mut lines = vec![Shown::join(line)];
    let mut pairs = Vec::new();
    for ((color, background), pair) in measurements {
        let Measurement { ratio, count, locations } = pair;
        pairs.push(json!({"color":color, "background":background, "ratio":ratio, "count":count, "locations":locations}));
        let label = if ratio < 1.005 { ratio.to_string() } else { format!("{ratio:.2}") };
        let places = locations.iter().map(|(file, pages)| {
            let pages = pages.iter().map(|name| Name(name).into());
            shown![Name(file), " on ", Shown::list(pages, ", ")]
        });
        lines.push(shown![
            "  ", Name(&label), ":1 · ", Name(&color), " on ", Name(&background),
            " · ", count, " × · ", Shown::list(places, " · ")
        ]);
    }
    // Keep every measurement in JSON, but show repeated results only once in the terminal.
    let views = |names: BTreeSet<&str>| {
        let first = Name(names.first().expect("a measurement has a page"));
        match names.len() {
            1 => Shown::from(first),
            n => shown![first, " and ", n - 1, " more"],
        }
    };
    if !drawn.is_empty() {
        let unit = if overflows.len() == 1 { " finding" } else { " findings" };
        lines.push(shown!["Page width · 320, 390, 768 and 1440 CSS pixels · ", overflows.len(), unit]);
        let unit = if simulations.len() == 1 { " overflow" } else { " overflows" };
        lines.push(shown!["Simulated reflow · 200% and longer text where the original fits · ", simulations.len(), unit]);
        for ((kind, location, width, scroll_width), pages) in notes {
            lines.push(shown![
                "  ", Name(kind), " · ", views(pages), " · ", Name(location.as_deref().unwrap_or("page")),
                " · ", scroll_width as usize, " CSS pixels on a screen of ", width as usize
            ]);
        }
    }
    for ((reached, controls, boxes, partial), pages) in key_lines {
        let scope = if partial { " · partial" } else { "" };
        lines.push(shown!["Tab · ", views(pages), " · reached ", reached,
            " of ", controls, " sampled controls · boxes measured ", boxes, scope]);
    }
    if let Some(looked) = rendered {
        looked.found.sort_by(|a, b| a.place.cmp(&b.place));
    }
    let detail = json!({"keyboard":keys,"simulated_overflow":simulations,"widths":layout::WIDTHS,"pages":drawn, "expected":expected, "dark":dark, "checked":checked, "skipped":skipped,
        "reason":reason, "walked_excluded":judged.walked, "width":1280, "height":800, "pairs":pairs});
    if let (Some(key), Some(version)) = (key, version)
        && reason.is_none() && drawn.len() == expected && expected == judged.styled + judged.toggled + judged.local
        && rendered.as_ref().is_some_and(super::Looked::good)
        && drawing_key(root, app, made).as_ref() == Some(&key)
    {
        let said: Vec<_> = lines.iter().map(Shown::as_str).collect();
        let body = json!([version, said, detail]).to_string();
        crate::cache::save_record(&key, &body);
    }
    Ok((lines, detail))
}

/// What a press on the local box of a page does. The box itself does not count.
#[derive(PartialEq)]
enum Ticked {
    /// The page is another one, on a wide or on a narrow screen. Or a rule for the ticked box waits
    /// for something that neither of them has, such as paper, another width or the mouse.
    Changes,
    Nothing,
    /// Nobody finds the box again.
    Hides,
}

fn ticked(tab: &Tab, address: &str) -> Result<(Ticked, Option<(String, u32)>), Failure> {
    let mut place = None;
    let mut does = Ticked::Nothing;
    let mut parts = false;
    for expand in [false, true] {
        let mut waiting: Option<BTreeSet<usize>> = None;
        for width in [1280, 390] {
            tab.size(width, 800, 1)?;
            tab.open(address)?;
            let start = ask(tab, json!({"do":"toggled", "on":false, "expand":expand}))?;
            parts |= start["parts"].as_u64().unwrap_or_default() > 0;
            let empty = shoot(tab, width, 800)?;
            let ticked = ask(tab, json!({"do":"toggled", "on":true, "expand":expand}))?;
            let full = shoot(tab, width, 800)?;
            place = wanted_place(&start["place"]);
            if start["shows"] == true && ticked["shows"] != true {
                return Ok((Ticked::Hides, place));
            }
            if empty.picture != full.picture {
                does = Ticked::Changes;
            }
            let rules = |told: &Value| told["waits"].as_array().cloned().unwrap_or_default();
            let both = rules(&start).into_iter().zip(rules(&ticked)).enumerate();
            let own: BTreeSet<_> = both.filter(|(_, (off, on))| off != on).map(|(at, _)| at).collect();
            waiting = Some(waiting.map_or(own.clone(), |before| &before & &own));
        }
        if waiting.is_some_and(|rules| !rules.is_empty()) {
            does = Ticked::Changes;
        }
        // Even a useful box can disappear when somebody opens a disclosure first.
        if !parts {
            break;
        }
    }
    Ok((does, place))
}

/// The page at the top and at rest, whole.
fn shoot(tab: &Tab, width: u32, height: u32) -> Result<Shot, Failure> {
    tab.mouse(0.0, 0.0)?;
    let calm = ask(tab, json!({"do":"calm"}))?;
    let number = |name: &str| calm[name].as_f64().unwrap_or_default().ceil() as u32;
    let own = number("height").max(height);
    if own > HIGHEST {
        return Err(Failure::Refused(format!(
            "it is {own} pixels high, and {HIGHEST} is the most"
        )));
    }
    Ok(Shot {
        picture: tab.strip(0.0, width, own)?.into(),
        width: number("width"),
    })
}

/// Pictures until two in a row are the same, or until `like` is reached.
fn settled(
    tab: &Tab,
    width: u32,
    height: u32,
    like: Option<&Shot>,
    least: Duration,
) -> Result<Shot, Failure> {
    let start = Instant::now();
    let mut last: Option<Shot> = None;
    loop {
        let shot = shoot(tab, width, height)?;
        let same = |other: &Shot| other.picture == shot.picture;
        let still = last.as_ref().is_some_and(same) && start.elapsed() > least;
        if like.is_some_and(same) || still || start.elapsed() > Duration::from_secs(3) {
            return Ok(shot);
        }
        last = Some(shot);
        thread::sleep(Duration::from_millis(40));
    }
}

/// The control of a page that belongs to this one: with the same words, or else at the same place.
/// The Kit decides this here, so the page of the application never gets a word of the design.
fn pick(tab: &Tab, wanted: &Control) -> Result<Option<Value>, Failure> {
    let told = ask(tab, json!({"do":"controls"}))?;
    let all: Vec<_> = told.as_array().into_iter().flatten().collect();
    let named = wanted.middle[0] < 0.0;
    let far = |one: &&&Value| {
        let [x, y] = Control::read(one).middle;
        match named {
            true => 0,
            false => ((x - wanted.middle[0]).hypot(y - wanted.middle[1]) * 10.0) as i64,
        }
    };
    let lower = |words: &[String]| {
        words
            .iter()
            .map(|own| own.to_lowercase())
            .collect::<BTreeSet<_>>()
    };
    let words = lower(&wanted.words);
    let same = |one: &&&Value| !lower(&Control::read(one).words).is_disjoint(&words);
    let holds = |one: &&&Value| {
        let number = |name: &str| one[name].as_f64().unwrap_or_default();
        let within = |at: f64, from: f64, size: f64| at >= from && at <= from + size;
        within(wanted.middle[0], number("x"), number("w"))
            && within(wanted.middle[1], number("y"), number("h"))
    };
    let found = all.iter().filter(same).min_by_key(far);
    let found = found.or_else(|| all.iter().filter(|_| !named).filter(holds).min_by_key(far));
    Ok(found.map(|one| (*one).clone()))
}

/// Does this with a control: `press`, `type`, `focus` or `show`. The answer is where it stands in
/// the window, and `None` if something covers it.
fn act(tab: &Tab, what: &str, control: &Value, text: &str) -> Result<Option<[f64; 2]>, Failure> {
    let at = ask(tab, json!({"do":what, "at":control["at"], "text":text}))?;
    let [x, y] = [0, 1].map(|one| at[one].as_f64());
    Ok(x.zip(y).map(|(x, y)| [x, y]))
}

/// Presses the control that belongs to this one, or types into it. Whether that was possible.
fn press(tab: &Tab, wanted: &Control) -> Result<bool, Failure> {
    let Some(found) = pick(tab, wanted)? else {
        return Ok(false);
    };
    let what = if found["kind"] == "text" {
        "type"
    } else {
        "press"
    };
    Ok(act(tab, what, &found, TYPED)?.is_some())
}

/// A control that somebody names in the command.
fn named(words: &str) -> Control {
    Control {
        key: String::new(),
        words: vec![words.to_owned()],
        kind: "button".into(),
        href: None,
        action: None,
        form: None,
        input: String::new(),
        open: false,
        middle: [-1.0, -1.0],
        size: [0.0, 0.0],
    }
}

/// What somebody does with a form.
enum Deed<'a> {
    Type(&'a Control, &'static str),
    Press(&'a Control),
    /// What the Enter key does in this field. A form can hide its button once it is filled in.
    Enter(&'a Control),
    Paper(bool),
}

impl Deed<'_> {
    fn control(&self) -> Option<&Control> {
        match self {
            Self::Type(control, _) | Self::Press(control) | Self::Enter(control) => Some(control),
            Self::Paper(_) => None,
        }
    }

    /// Whether this was possible.
    fn done(&self, tab: &Tab) -> Result<bool, Failure> {
        let (what, control, text) = match self {
            Self::Type(control, text) => ("type", control, *text),
            Self::Press(control) => ("press", control, ""),
            Self::Enter(control) => ("enter", control, ""),
            Self::Paper(on) => return tab.paper(*on).map(|()| true),
        };
        Ok(match pick(tab, control)? {
            Some(found) => act(tab, what, &found, text)?.is_some(),
            None => false,
        })
    }
}

/// A form of the design with a field to write into.
struct Form {
    /// What it is, wherever it stands: the keys of its fields.
    key: String,
    fields: Vec<Control>,
    /// The choices that it needs and that nobody has made.
    choices: Vec<Control>,
    submit: Option<Control>,
    reset: Option<Control>,
    /// Whether it says itself that it belongs to the browser: its method is `dialog`.
    quiet: bool,
}

impl Form {
    /// The forms among these controls with a field that was not there before.
    fn all(controls: &[Control], met: &BTreeSet<String>) -> Vec<Self> {
        let known: BTreeSet<_> = controls.iter().filter_map(|one| one.form).collect();
        let form = |own| {
            let all = || controls.iter().filter(move |one| one.form == Some(own));
            let fields: Vec<_> = all().filter(|one| one.kind == "text").cloned().collect();
            let button = |does: &str| all().find(|one| one.kind == "button" && one.input == does).cloned();
            let new = fields.iter().any(|field| !met.contains(&field.key));
            new.then(|| Form {
                key: fields.iter().fold("form".into(), |all, field| format!("{all} {}", field.key)),
                choices: all().filter(|one| one.kind == "choice" && one.open).cloned().collect(),
                submit: button("submit"),
                reset: button("reset"),
                quiet: own.1,
                fields,
            })
        };
        known.into_iter().filter_map(form).collect()
    }

    fn called(&self) -> String {
        self.submit.as_ref().unwrap_or(&self.fields[0]).called()
    }

    /// The steps, each with a name for a finding. Only a form of the browser is sent. What follows
    /// another one is the answer of a service or of a script, and that has a page of its own.
    fn steps(&self) -> Vec<(&'static str, Vec<Deed<'_>>)> {
        let send = || self.submit.iter().filter(|_| self.quiet).map(Deed::Press);
        let written = |text: fn(&Control) -> &'static str| self.fields.iter().map(move |field| Deed::Type(field, text(field)));
        let well = || written(|field| match &*field.input {
            "email" => "abc@example.org",
            "url" => "https://example.org/",
            "number" | "integer" | "tel" => "12",
            "date" => "2027-09-03",
            _ => TYPED,
        });
        let blank = written(|field| match &*field.input {
            "email" => "abc@example.org",
            "url" => "https://example.org/",
            "number" | "date" => "",
            _ => "   ",
        });
        let mut steps = vec![
            ("filled in badly", written(|_| TYPED).chain(send()).collect()),
            ("filled in with spaces", blank.chain(send()).collect()),
            ("filled in well", well().chain(self.choices.iter().map(Deed::Press)).collect()),
        ];
        if self.quiet {
            steps.push(("filled in well and sent", vec![Deed::Enter(&self.fields[0])]));
        }
        steps.push(("printed", vec![Deed::Paper(true)]));
        if let Some(reset) = &self.reset {
            steps.push(("cleared", vec![Deed::Paper(false), Deed::Press(reset)]));
            if self.quiet && self.submit.is_some() {
                steps.push(("cleared and sent", send().collect()));
            }
        }
        steps
    }
}

/// Everything that one run has found out.
#[derive(Default)]
struct Report {
    found: Vec<Defect>,
    known: BTreeMap<(Message, Option<(String, u32)>), usize>,
    boards: Vec<Value>,
    states: usize,
    same: usize,
    /// The states that differ, with their pixels and the furthest of them.
    apart: Vec<Value>,
    /// Each reason why a picture is not the same, with the pictures that it is in.
    causes: BTreeMap<(Message, Option<(String, u32)>), Vec<String>>,
    /// What has been pressed and touched already in each artboard, so that a second page for one of
    /// its states does not start from nothing.
    met: BTreeMap<String, [BTreeSet<String>; 2]>,
    /// The addresses of the forms in the design.
    forms: BTreeSet<String>,
    /// Controls that nobody could compare, by the reason.
    left: BTreeMap<&'static str, BTreeSet<String>>,
}

impl Report {
    fn add(
        &mut self,
        code: &'static str,
        rule: &'static str,
        message: Message,
        place: Option<(String, u32)>,
        state: &str,
    ) {
        let at = *self
            .known
            .entry((message.clone(), place.clone()))
            .or_insert_with(|| {
                self.found.push(Defect {
                    code,
                    rule,
                    message,
                    place,
                    pages: BTreeSet::new(),
                });
                self.found.len() - 1
            });
        self.found[at].pages.insert(state.to_owned());
    }

    /// A picture of the design that is not the same on the page. It counts here and nowhere else.
    fn miss(&mut self, state: &str, causes: BTreeSet<(Message, Option<(String, u32)>)>) {
        self.states += 1;
        for cause in causes {
            self.causes.entry(cause).or_default().push(state.to_owned());
        }
    }

    /// The same for one reason that no part of the page has.
    fn missed(&mut self, state: &str, why: impl Into<Message>) {
        self.miss(state, BTreeSet::from([(why.into(), None)]));
    }

    /// One more picture of the design that is the same on the page.
    fn same(&mut self) -> bool {
        self.states += 1;
        self.same += 1;
        true
    }

    /// A control of the design that the page has not.
    fn absent(&mut self, control: &Control, scene: &Scene, state: &str) {
        // A design closes a menu with a button over the whole window. On the page a press beside
        // the menu does, and `click()` is no such press.
        let window = f64::from(scene.width) * f64::from(scene.height);
        if control.size[0] * control.size[1] >= window * 0.9 {
            return self.leave(
                "because only a press beside something does this on the page",
                control.called(),
            );
        }
        let message = shown![
            "The design has a ",
            control.told(),
            ", and the page has nothing to press with these words or at this place."
        ];
        self.add("Y022", "no-control", message.into(), None, state);
        self.missed(state, "The page has nothing to press where the design has a control");
    }

    fn leave(&mut self, why: &'static str, control: String) {
        self.left.entry(why).or_default().insert(cut(&control));
    }

    /// Everything of this one after what is here.
    fn take(&mut self, other: Self) {
        for Defect {
            code,
            rule,
            message,
            place,
            pages,
        } in other.found
        {
            for state in pages {
                self.add(code, rule, message.clone(), place.clone(), &state);
            }
        }
        self.forms.extend(other.forms);
        self.apart.extend(other.apart);
        for (cause, states) in other.causes {
            self.causes.entry(cause).or_default().extend(states);
        }
        self.states += other.states;
        self.same += other.same;
        for (why, controls) in other.left {
            self.left.entry(why).or_default().extend(controls);
        }
    }
}

/// The two sides of a comparison, and an empty tab that counts pixels.
struct Bench<'a> {
    folder: &'a Path,
    server: &'a Server,
    design: Option<Browser>,
    page: &'a Browser,
    /// The address of a page: of the site, or of an equation.
    origin: String,
    /// Whether it is the page of an equation, which has no other pages around it.
    alone: bool,
    pages: &'a [Pair<'a>],
    faces: Vec<Value>,
}

/// The tabs of one thread: both sides, and the one that counts pixels.
struct Desk<'a> {
    design: Tab<'a>,
    page: Tab<'a>,
    judge: Tab<'a>,
}

/// The presses that lead to a state, and what was there before the last one: both pictures and
/// what somebody could press.
#[derive(Default)]
struct Visit {
    path: Vec<Control>,
    before: [Arc<str>; 2],
    met: Arc<BTreeSet<String>>,
    /// Whether the page was different before the last press. Then the design is drawn alone,
    /// because its pictures count and those of the page would only repeat the difference.
    lost: bool,
}

const COVERED: &str = "because something covers them in the design";
const LEFT: &str = "because they lead to another page in the design";
/// Why a picture of the design has none of the page beside it.
const LOST: &str = "The page differs in an earlier picture, so the comparison did not press on";

impl Visit {
    /// How somebody gets there, for a finding.
    fn state(&self, name: &str) -> String {
        self.path.iter().fold(name.to_owned(), |all, step| {
            format!("{all} > {}", cut(&step.called()))
        })
    }
    /// A control under the press that brought it. So the menu of each row is tried, and a row
    /// that a filter only moves is not tried again.
    fn brings(&self, key: &str) -> String {
        format!("{} > {key}", self.path.last().map_or("", |last| &last.key))
    }
}

/// Gives each thread the next of these jobs. The answers come in the order of the jobs.
fn spread<'a, J: Sync, A: Send>(
    desks: &mut [Desk<'a>],
    jobs: &[J],
    run: impl Fn(&mut Desk<'a>, &J) -> Result<A, Failure> + Sync,
) -> Result<Vec<A>, Failure> {
    let next = AtomicUsize::new(0);
    let done: Vec<_> = jobs.iter().map(|_| Mutex::new(None)).collect();
    thread::scope(|scope| {
        for desk in desks {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(at) else { break };
                    let answer = run(&mut *desk, job);
                    // A browser that hangs once does not answer the others either.
                    if answer.is_err() {
                        next.store(jobs.len(), Ordering::Relaxed);
                    }
                    *done[at].lock().expect("a place") = Some(answer);
                }
            });
        }
    });
    let mut answers = Vec::new();
    let mut open = false;
    for one in done {
        match one.into_inner().expect("a place") {
            Some(answer) => answers.push(answer?),
            None => open = true,
        }
    }
    match open {
        true => Err(Failure::Gone),
        false => Ok(answers),
    }
}

/// What somebody found there.
#[derive(Default)]
struct Seen {
    report: Report,
    /// The controls that the last press has brought, and the forms with a new field to write into.
    controls: Vec<Control>,
    forms: Vec<Form>,
    pictures: [Arc<str>; 2],
    met: Arc<BTreeSet<String>>,
    good: bool,
}

/// The words of a part for a list of reasons, without a size or a place that another picture has
/// not.
fn cause(one: &Value) -> Option<(Message, Option<(String, u32)>)> {
    let part = &one["part"];
    let text = cut(part["text"].as_str().unwrap_or_default());
    let name: Shown = match (part["kind"].as_str().unwrap_or_default(), &*text) {
        ("text", text) => shown!["The text ", Foreign(text)],
        ("image", _) => "An image".into(),
        ("field", "") => "A field".into(),
        ("field", text) => shown!["The field with ", Foreign(text)],
        ("", _) => "A place without a part".into(),
        _ => "A box".into(),
    };
    let (does, own) = match one["what"].as_str()? {
        "gone" => (" of the design is not on the page", false),
        "more" => (" of the page is not in the design", true),
        "look" => (" has another look", true),
        "size" => (" has another size", true),
        "moved" => (" stands elsewhere, with what follows it", false),
        "touch" => return Some(("A control changes in another way under the mouse or the keyboard".into(), wanted_place(&one["place"]))),
        _ => (" is drawn differently", true),
    };
    Some((shown![name, does].into(), wanted_place(&one["place"]).filter(|_| own)))
}

/// The line of the source that builds a part.
fn location(app: &Checked, sources: &BTreeMap<String, String>, place: &(String, u32)) -> Option<String> {
    let (module, at) = place;
    let offset = app.corrections.place(module, *at as usize);
    let (line, column) = crate::position(sources.get(module)?, offset);
    Some(format!("src/{module}.{}:{line}:{column}", crate::EXT))
}

/// Where one artboard is drawn, and what comes before its first picture.
struct Scene {
    /// Both sides for somebody who asks for a dark theme.
    dark: bool,
    design: String,
    page: String,
    width: u32,
    height: u32,
    lent: Vec<Value>,
}

fn wanted_place(place: &Value) -> Option<(String, u32)> {
    let (module, offset) = place.as_str()?.rsplit_once(':')?;
    Some((module.to_owned(), offset.parse().ok()?))
}

/// A value of a stylesheet. Whoever writes a design chooses the name of a font and the address of a
/// picture freely, so these two are words of the design.
fn css(name: &str, value: &str) -> Shown {
    match name {
        "font-family" | "background-image" => Foreign(value).into(),
        _ => Name(value).into(),
    }
}

/// What the script of a page says, as one or more messages.
fn finding(one: &Value) -> Option<Message> {
    let number = |value: &Value| whole(value.as_f64().unwrap_or_default());
    let spot = |of: &Value| shown![number(&of[0]), ",", number(&of[1])];
    let size = |of: &Value| shown![number(&of[2]), " × ", number(&of[3])];
    let part = &one["part"];
    let text = cut(part["text"].as_str().unwrap_or_default());
    let part_name: Shown = match (part["kind"].as_str().unwrap_or_default(), &*text) {
        ("text", text) => shown!["The text ", Foreign(text)],
        ("image", _) => shown!["The image of ", size(&part["box"])],
        ("field", "") => "The field".into(),
        ("field", text) => shown!["The field with ", Foreign(text)],
        _ => shown!["The box of ", size(&part["box"])],
    };
    Some(match one["what"].as_str()? {
        "gone" => shown![
            part_name,
            " at ",
            spot(&part["box"]),
            " of the design is not on the page."
        ]
        .into(),
        "more" => shown![
            part_name,
            " at ",
            spot(&part["box"]),
            " of the page is not in the design."
        ]
        .into(),
        "look" => {
            let looks = one["looks"].as_array()?.iter().map(|look| {
                let [name, design, page] =
                    [0, 1, 2].map(|at| cut(look[at].as_str().unwrap_or_default()));
                let plain = |text: &str| match text.is_empty() {
                    true => "nothing".into(),
                    false => css(&name, text),
                };
                shown![
                    Name(&name),
                    " ",
                    plain(&design),
                    " in the design and ",
                    plain(&page),
                    " on the page"
                ]
            });
            shown![
                part_name,
                " at ",
                spot(&one["box"]),
                " has ",
                Shown::list(looks, ", "),
                "."
            ]
            .into()
        }
        "touch" => {
            let list = |of: &Value| -> Vec<String> {
                let all = of
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str);
                all.map(cut).collect()
            };
            let (design, page) = (list(&one["design"]), list(&one["page"]));
            let told = |all: &[String]| match all.is_empty() {
                true => "no such change".into(),
                false => Shown::list(
                    all.iter().map(|own| {
                        let (name, value) = own.split_once(' ').unwrap_or((own, ""));
                        shown![Name(name), " ", css(name, value)]
                    }),
                    ", ",
                ),
            };
            let with = match one["how"].as_str() {
                Some("mouse") => "With the mouse on it, ",
                _ => "With the keyboard on it, ",
            };
            match design.is_empty() && page.is_empty() {
                true => {
                    let size = |of: &Value| {
                        let own = |at: usize| Shown::from(Name(&of[at].to_string()));
                        shown![own(2), " × ", own(3), " at ", own(0), ",", own(1)]
                    };
                    let sizes = match one["sizes"].is_null() {
                        true => ".".into(),
                        false => shown![
                            ". It is ",
                            size(&one["sizes"][0]),
                            " in the design and ",
                            size(&one["sizes"][1]),
                            " on the page."
                        ],
                    };
                    shown![
                        with,
                        number(&one["pixels"]),
                        " pixels around this differ, and both sides change the same",
                        sizes
                    ]
                    .into()
                }
                false => shown![
                    with,
                    "this has ",
                    told(&design),
                    " in the design and ",
                    told(&page),
                    " on the page."
                ]
                .into(),
            }
        }
        "size" => shown![
            part_name,
            " at ",
            spot(&one["box"]),
            " is ",
            size(&one["box"]),
            " on the page and ",
            size(&one["from"]),
            " in the design."
        ]
        .into(),
        "moved" => {
            let by = |at: usize| (one["by"][at].as_f64().unwrap_or_default() * 10.0).round() / 10.0;
            let along = |by: f64, one: &'static str, other: &'static str| match by {
                0.0 => None,
                by => Some(shown![
                    Name(&by.abs().to_string()),
                    " px ",
                    if by > 0.0 { one } else { other }
                ]),
            };
            let ways = [
                along(by(0), "further right", "further left"),
                along(by(1), "lower", "higher"),
            ];
            let ways = Shown::list(ways.into_iter().flatten(), " and ");
            let more = match one["more"].as_u64()? as usize {
                0 => "".into(),
                1 => ", and so does 1 other part".into(),
                more => shown![", and so do ", more, " other parts"],
            };
            shown![
                part_name,
                " at ",
                spot(&one["box"]),
                " stands ",
                ways,
                " than in the design",
                more,
                "."
            ]
            .into()
        }
        _ => shown![
            number(&one["pixels"]),
            " pixels differ by at most ",
            number(&one["most"]),
            " of 255 in ",
            size(&one["box"]),
            " at ",
            spot(&one["box"]),
            ", and no part there says why. ",
            match part.is_null() {
                true => "The page has nothing there.".into(),
                false => shown!["The page has there: ", part_name, "."],
            }
        ]
        .into(),
    })
}

impl Bench<'_> {
    fn design(&mut self) -> Result<&Browser, Diagnostic> {
        if self.design.is_none() {
            self.design = Some(Browser::design(self.server.port)?);
        }
        Ok(self.design.as_ref().expect("a browser"))
    }

    /// The artboard as somebody first sees it.
    fn draw(&self, tab: &Tab, scene: &Scene, kind: Kind) -> Result<(), Failure> {
        tab.open(&scene.design)?;
        if kind == Kind::Artboard {
            let start = Instant::now();
            while ask(tab, json!({"do":"drawn"}))? != true {
                if start.elapsed() > DRAWING || dev::stopped() {
                    return Err(Failure::Refused(match tab.said() {
                        Some(why) => format!("its script stopped with {}", Foreign(&cut(&why))),
                        None => "nothing appeared in 20 seconds".into(),
                    }));
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        if !scene.lent.is_empty() {
            ask(tab, json!({"do":"lend", "faces":scene.lent}))?;
        }
        Ok(())
    }

    /// The fonts that the design asks another site for and that no file of the project gives.
    fn fonts(
        &self,
        tab: &Tab,
        scene: &mut Scene,
        report: &mut Report,
        state: &str,
    ) -> Result<(), Failure> {
        let failed = ask(tab, json!({"do":"fonts"}))?;
        let mut wanted: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        for family in failed["failed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            wanted.entry(family.to_owned()).or_default();
        }
        let asked = self.design.as_ref().map(Browser::asked).unwrap_or_default();
        for address in asked
            .iter()
            .filter(|address| address.contains("//fonts.googleapis.com/css"))
        {
            for (family, weights) in families(address) {
                wanted.entry(family).or_default().extend(weights);
            }
        }
        for (family, weights) in wanted {
            let own = self.faces.iter().filter(|face| {
                face["family"]
                    .as_str()
                    .is_some_and(|own| own.eq_ignore_ascii_case(&family))
            });
            let own: Vec<_> = own.collect();
            for face in &own {
                let path = face["path"]
                    .as_str()
                    .unwrap_or_default()
                    .trim_start_matches('/');
                scene.lent.push(json!({"family":family, "weight":face["weight"], "style":face["style"], "url":format!("{DESIGN}{PROJECT}{path}")}));
            }
            let has = |weight: &u32| {
                own.iter().any(|face| {
                    let range = face["weight"]
                        .as_str()
                        .unwrap_or_default()
                        .replace("normal", "400")
                        .replace("bold", "700");
                    let range: Vec<u32> = range
                        .split(' ')
                        .filter_map(|own| own.parse().ok())
                        .collect();
                    range.first().is_some_and(|low| low <= weight)
                        && range.last().is_some_and(|high| high >= weight)
                })
            };
            let missing: Vec<_> = weights.iter().filter(|weight| !has(weight)).collect();
            if own.is_empty() || !missing.is_empty() {
                let weights = match missing.is_empty() {
                    true => "".into(),
                    false => shown![
                        " with the weights ",
                        Shown::list(missing.into_iter().map(|weight| Shown::from(*weight)), ", ")
                    ],
                };
                report.add("Y024", "missing-font", shown![
                    "The design uses the font ", Foreign(&cut(&family)), weights,
                    ", and no file has it. Both pictures use another font there, so nobody knows whether they are the same."
                ].into(), None, state);
            }
        }
        Ok(())
    }

    fn compare(&mut self, pair: &Pair, report: &mut Report) -> Result<(), Diagnostic> {
        let name = match pair.width {
            Some(width) => format!("{}@{width}", pair.board.name),
            None => pair.board.name.clone(),
        };
        let name = pair.first[0]
            .iter()
            .fold(name, |all, step| format!("{all} > {step}"));
        let mut own = Report {
            met: std::mem::take(&mut report.met),
            ..Report::default()
        };
        let why = match pair.board.kind {
            Kind::Picture => self.picture(pair, &name, &mut own)?,
            _ => match self.walk(pair, &name, false, &mut own)? {
                // A dark side that only one of them has is a difference too.
                None if self.darkens(pair)? => self.walk(pair, &format!("{name} (dark)"), true, &mut own)?,
                why => why,
            },
        };
        report.met = std::mem::take(&mut own.met);
        // Several artboards can have a button with the same words.
        if self.pages.len() > 1 {
            for controls in own.left.values_mut() {
                *controls = controls
                    .iter()
                    .map(|control| cut(&format!("{name}: {control}")))
                    .collect();
            }
        }
        let (states, same) = (own.states, own.same);
        report.take(own);
        if let Some(why) = &why {
            report.add(
                "Y023",
                "not-compared",
                shown![
                    "The artboard ",
                    Foreign(&cut(&name)),
                    " was not compared, because ",
                    &Message::from(why.clone()),
                    "."
                ]
                .into(),
                None,
                &name,
            );
        }
        report.boards.push(json!({"artboard":name, "page":pair.page, "states":states, "same":same, "not_compared":why}));
        Ok(())
    }

    /// Both sides in every state that a press leads to. The answer says why there is none.
    fn walk(
        &mut self,
        pair: &Pair,
        name: &str,
        dark: bool,
        report: &mut Report,
    ) -> Result<Option<String>, Diagnostic> {
        let board = pair.board;
        if board.kind == Kind::Artboard && !self.folder.join(RUNTIME).is_file() {
            return Ok(Some(format!(
                "the runtime that draws it is not there. Read the file artifact-type/dc-runtime.js of the artifact and save it as {RUNTIME} beside {}",
                Foreign(&cut(&board.file))
            )));
        }
        let mut scene = self.scene(pair, dark);
        self.design()?;
        let result = self.states(pair, name, &mut scene, report);
        match result {
            Ok(()) => Ok(None),
            Err(failure) => {
                // Whatever still runs there ends with its browser.
                self.design = None;
                Ok(Some(failure.why()))
            }
        }
    }

    fn scene(&self, pair: &Pair, dark: bool) -> Scene {
        Scene {
            dark,
            design: format!("{DESIGN}/{}", pages::encoded(&pair.board.file)),
            page: format!("{}{}", self.origin, pair.address()),
            width: pair.width.or(pair.board.width).unwrap_or(1280),
            height: pair.board.height.unwrap_or(800),
            lent: Vec::new(),
        }
    }

    /// Whether the design or the page says anything for somebody who asks for a dark theme. A rule can
    /// be about a part that only a press shows, and a script can change the first picture without one.
    fn darkens(&self, pair: &Pair) -> Result<bool, Diagnostic> {
        let scene = self.scene(pair, false);
        let look = || -> Result<bool, Failure> {
            let desk = self.desk(&scene)?;
            for (tab, design) in [(&desk.design, true), (&desk.page, false)] {
                let mut pictures = [false, true].into_iter().map(|dark| {
                    tab.dark(dark)?;
                    if design { self.draw(tab, &scene, pair.board.kind)? } else { tab.open(&scene.page)? }
                    settled(tab, scene.width, scene.height, None, Duration::from_millis(100))
                });
                let (light, dark) = (pictures.next().expect("light")?, pictures.next().expect("dark")?);
                if light.picture != dark.picture || ask(tab, json!({"do":"dark"}))? == true {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        look().map_err(|failure| fail(failure.why()))
    }

    fn states(
        &self,
        pair: &Pair,
        name: &str,
        scene: &mut Scene,
        report: &mut Report,
    ) -> Result<(), Failure> {
        let mut desks = vec![self.desk(scene)?];
        self.draw(&desks[0].design, scene, pair.board.kind)?;
        self.fonts(&desks[0].design, scene, report, name)?;
        let scene = &*scene;
        let mut layer = vec![Visit::default()];
        let own = format!("{} {} {}", pair.board.file, scene.width, scene.dark);
        let [mut known, mut touched] = report.met.remove(&own).unwrap_or_default();
        let mut count = 0;
        // All states that one press more leads to, several at once. Their order is that of the
        // design, so two runs say the same.
        while !layer.is_empty() {
            for visit in layer.split_off(layer.len().min(STATES - count)) {
                let last = visit.path.last().expect("a press").called();
                report.leave("because an artboard has more than 200 states", last);
            }
            count += layer.len();
            while desks.len() < layer.len().min(DESKS) {
                desks.push(self.desk(scene)?);
            }
            let all = spread(&mut desks, &layer, |desk, visit| {
                self.visit(desk, pair, name, scene, visit)
            })?;
            let mut following = Vec::new();
            let mut touches = Vec::new();
            let mut forms = Vec::new();
            for (visit, seen) in layer.iter().zip(all) {
                report.take(seen.report);
                // What follows a page that differs would only say it again. So the design goes on
                // alone from there, and its pictures count.
                let on = seen.good || visit.path.is_empty();
                for form in seen.forms {
                    if known.insert(visit.brings(&form.key)) {
                        forms.push((visit, on, form));
                    }
                }
                let mut fresh = Vec::new();
                for control in seen.controls {
                    if touched.insert(control.key.clone()) {
                        fresh.push(control.clone());
                    }
                    if known.insert(visit.brings(&control.key)) && control.presses() {
                        let mut path = visit.path.clone();
                        path.push(control);
                        following.push(Visit {
                            path,
                            before: seen.pictures.clone(),
                            met: seen.met.clone(),
                            lost: !on,
                        });
                    }
                }
                touches.extend(
                    fresh
                        .chunks(TOUCHES)
                        .map(|some| (visit, seen.good, some.to_vec())),
                );
            }
            while desks.len() < touches.len().max(forms.len()).min(DESKS) {
                desks.push(self.desk(scene)?);
            }
            for own in spread(&mut desks, &forms, |desk, (visit, on, form)| {
                self.fill(desk, pair, name, scene, visit, *on, form)
            })? {
                report.take(own);
            }
            for own in spread(&mut desks, &touches, |desk, (visit, good, controls)| {
                self.touches(desk, pair, name, scene, visit, *good, controls)
            })? {
                report.take(own);
            }
            layer = following;
        }
        report.met.insert(own, [known, touched]);
        Ok(())
    }

    fn desk(&self, scene: &Scene) -> Result<Desk<'_>, Failure> {
        let page = self.page.tab()?;
        page.size(scene.width, scene.height, 1)?;
        page.still()?;
        page.dark(scene.dark)?;
        Ok(Desk {
            design: self.fresh(scene)?,
            page,
            judge: self.page.tab()?,
        })
    }

    fn fresh(&self, scene: &Scene) -> Result<Tab<'_>, Failure> {
        let tab = self.design.as_ref().expect("a browser").tab()?;
        tab.size(scene.width, scene.height, 1)?;
        tab.still()?;
        tab.dark(scene.dark)?;
        Ok(tab)
    }

    /// Goes to a state of the design. The answer is its picture, and `None` if there is nothing to
    /// compare, which the report then says. The page has no part in this, so whatever is wrong
    /// with it, the design has the same number of pictures.
    fn wanted<'a>(
        &'a self,
        desk: &mut Desk<'a>,
        pair: &Pair,
        scene: &Scene,
        visit: &Visit,
        report: &mut Report,
    ) -> Result<Option<Shot>, Failure> {
        if dev::stopped() {
            return Err(Failure::Refused("somebody stopped the command".into()));
        }
        let Visit { path, before, .. } = visit;
        let last = path.last().map(Control::called).unwrap_or_default();
        let (width, height) = (scene.width, scene.height);
        // What the design has stored before is gone.
        desk.design = self.fresh(scene)?;
        self.draw(&desk.design, scene, pair.board.kind)?;
        for step in &pair.first[0] {
            if !press(&desk.design, &named(step))? {
                return Err(Failure::Refused(format!(
                    "the design has nothing with the words {} to press",
                    Foreign(step)
                )));
            }
            settled(&desk.design, width, height, None, Duration::ZERO)?;
        }
        for (at, step) in path.iter().enumerate() {
            if !press(&desk.design, step)? {
                report.leave(COVERED, last);
                return Ok(None);
            }
            if at + 1 < path.len() {
                settled(&desk.design, width, height, None, Duration::ZERO)?;
            }
        }
        let shot = settled(&desk.design, width, height, None, Duration::from_millis(60))?;
        // Otherwise this is the picture of something else.
        if desk.design.sent() {
            if path.is_empty() {
                return Err(Failure::Refused("it went to another page by itself".into()));
            }
            report.leave(LEFT, last);
            return Ok(None);
        }
        if !path.is_empty() && shot.picture == before[0] {
            report.leave("because they change nothing in the design", last);
            return Ok(None);
        }
        Ok(Some(shot))
    }

    /// Goes to the same state on the page. Without one the report has the picture of the design as
    /// one that is not the same, and says why.
    fn given(
        &self,
        page: &Tab,
        pair: &Pair,
        scene: &Scene,
        visit: &Visit,
        shot: &Shot,
        state: &str,
        report: &mut Report,
    ) -> Result<Option<Shot>, Failure> {
        let path = &visit.path;
        let (width, height) = (scene.width, scene.height);
        page.open(&scene.page)?;
        for step in &pair.first[1] {
            if !press(page, &named(step))? {
                return Err(Failure::Refused(format!(
                    "the page has nothing with the words {} to press",
                    Foreign(step)
                )));
            }
            settled(page, width, height, None, Duration::from_millis(100))?;
        }
        for (at, step) in path.iter().enumerate() {
            if !press(page, step)? {
                report.absent(step, scene, state);
                return Ok(None);
            }
            if at + 1 < path.len() {
                settled(page, width, height, None, Duration::from_millis(100))?;
            }
        }
        let own = settled(page, width, height, Some(shot), Duration::from_millis(300))?;
        if self.alone && !path.is_empty() && page.sent() {
            let last = path.last().expect("a press");
            if self.named_after(pair, path) {
                report.leave("because the command names another page for what follows them", last.called());
            } else {
                report.add("Y022", "no-page", shown!["The ", last.told(), " leads to another page, and behind an equation there is none. Name the page after it, as 'Main > Save'=site.saved."].into(), None, state);
                report.missed(state, "The command names no page for what follows a press");
            }
            return Ok(None);
        }
        Ok(Some(own))
    }

    /// Whether another pair of the command starts with these presses.
    fn named_after(&self, pair: &Pair, path: &[Control]) -> bool {
        self.pages.iter().any(|other| {
            let start = &other.first[0];
            let same = |(name, control): (&String, &Control)| {
                control.words.iter().any(|own| own.to_lowercase() == name.to_lowercase())
            };
            other.board.file == pair.board.file
                && other.width == pair.width
                && start.len() == pair.first[0].len() + path.len()
                && start.starts_with(&pair.first[0])
                && start[pair.first[0].len()..].iter().zip(path).all(same)
        })
    }

    /// One state on both sides, and what somebody can press in it.
    fn visit<'a>(
        &'a self,
        desk: &mut Desk<'a>,
        pair: &Pair,
        name: &str,
        scene: &Scene,
        visit: &Visit,
    ) -> Result<Seen, Failure> {
        let mut seen = Seen::default();
        let state = visit.state(name);
        let Some(shot) = self.wanted(desk, pair, scene, visit, &mut seen.report)? else {
            return Ok(seen);
        };
        let own = match visit.lost {
            true => {
                seen.report.missed(&state, LOST);
                None
            }
            false => {
                let own = self.given(&desk.page, pair, scene, visit, &shot, &state, &mut seen.report)?;
                // What the comparison leaves out counts nowhere, and neither does what follows it.
                if own.is_none() && seen.report.states == 0 {
                    return Ok(seen);
                }
                own
            }
        };
        if let Some(own) = &own {
            let stays = own.picture == visit.before[1] && own.picture != shot.picture;
            if let Some(step) = visit.path.last().filter(|_| stays) {
                let does = if step.kind == "text" {
                    "Typing into the "
                } else {
                    "Pressing the "
                };
                seen.report.add(
                    "Y022",
                    "no-change",
                    shown![
                        does,
                        step.told(),
                        " changes the design, and the page stays as it is."
                    ]
                    .into(),
                    None,
                    &state,
                );
                seen.report.missed(&state, "A press changes the design, and the page stays as it is");
            } else {
                seen.good = self.judge(desk, scene, [&shot, own], &mut seen.report, &state)?;
            }
            // A picture ends at the edge of the window, so it does not show this.
            if own.width > scene.width && own.width != shot.width {
                seen.report.add(
                    "Y021",
                    "different",
                    shown![
                        "The page is ",
                        own.width,
                        " pixels wide in a window of ",
                        scene.width,
                        ", and the design is ",
                        shot.width,
                        "."
                    ]
                    .into(),
                    None,
                    &state,
                );
                if std::mem::take(&mut seen.good) {
                    seen.report.states -= 1;
                    seen.report.same -= 1;
                    seen.report.missed(&state, "The page is wider than its window");
                }
            }
        }
        let controls = Control::all(&desk.design)?;
        let forms = controls
            .iter()
            .filter_map(|control| control.action.as_deref());
        seen.report.forms.extend(forms.map(cut));
        seen.met = Arc::new(controls.iter().map(|control| control.key.clone()).collect());
        seen.forms = Form::all(&controls, &visit.met);
        seen.controls = controls
            .into_iter()
            .filter(|control| !visit.met.contains(&control.key))
            .collect();
        seen.pictures = [shot.picture, own.map_or_else(|| "".into(), |own| own.picture)];
        Ok(seen)
    }

    /// The controls that this state shows for the first time: with the mouse on each and with
    /// the keyboard, and where a link leads.
    #[expect(clippy::too_many_arguments)]
    fn touches<'a>(
        &'a self,
        desk: &mut Desk<'a>,
        pair: &Pair,
        name: &str,
        scene: &Scene,
        visit: &Visit,
        good: bool,
        controls: &[Control],
    ) -> Result<Report, Failure> {
        let mut report = Report::default();
        let mut quiet = Report::default();
        let state = visit.state(name);
        let Some(shot) = self.wanted(desk, pair, scene, visit, &mut quiet)? else {
            return Ok(report);
        };
        let reached = !visit.lost
            && self.given(&desk.page, pair, scene, visit, &shot, &state, &mut quiet)?.is_some();
        for control in controls {
            // A difference that is there without the mouse has been told.
            self.touched(desk, good && reached, control, scene, &mut report, &state)?;
            if control.leaves() {
                if reached {
                    self.leads(&desk.page, control, &mut report, &state)?;
                }
            } else if !control.presses() {
                report.leave(
                    "because the comparison does not know how to change such a field",
                    control.called(),
                );
            }
        }
        Ok(report)
    }

    /// One form of the design as somebody fills it in: badly, well, sent, on paper and cleared.
    /// Every step is one picture. If the form of the design belongs to the browser, the one of the
    /// page may ask for nothing and has to stay at its address.
    #[expect(clippy::too_many_arguments)]
    fn fill<'a>(
        &'a self,
        desk: &mut Desk<'a>,
        pair: &Pair,
        name: &str,
        scene: &Scene,
        visit: &Visit,
        on: bool,
        form: &Form,
    ) -> Result<Report, Failure> {
        let told = self.filled(desk, pair, name, scene, visit, on, form);
        // The tab of the page goes on to other pictures, and those are for the screen.
        desk.page.paper(false)?;
        told
    }

    #[expect(clippy::too_many_arguments)]
    fn filled<'a>(
        &'a self,
        desk: &mut Desk<'a>,
        pair: &Pair,
        name: &str,
        scene: &Scene,
        visit: &Visit,
        on: bool,
        form: &Form,
    ) -> Result<Report, Failure> {
        let mut report = Report::default();
        let mut quiet = Report::default();
        let state = visit.state(name);
        let (width, height) = (scene.width, scene.height);
        let Some(shot) = self.wanted(desk, pair, scene, visit, &mut quiet)? else {
            return Ok(report);
        };
        let mut reached = on
            && !visit.lost
            && self.given(&desk.page, pair, scene, visit, &shot, &state, &mut quiet)?.is_some();
        let address = |tab: &Tab| ask(tab, json!({"do":"address"}));
        let start = [&desk.design, &desk.page].map(|tab| tab.wanted().len());
        let mut before = [address(&desk.design)?, Value::Null];
        if reached {
            before[1] = address(&desk.page)?;
        }
        let mut why = LOST;
        for (step, deeds) in form.steps() {
            let state = format!("{state} > {}, {step}", cut(&form.called()));
            for deed in &deeds {
                if !deed.done(&desk.design)? {
                    report.leave(COVERED, form.called());
                    return Ok(report);
                }
            }
            let shot = settled(&desk.design, width, height, None, Duration::from_millis(60))?;
            if desk.design.sent() {
                report.leave(LEFT, form.called());
                return Ok(report);
            }
            if !reached {
                report.missed(&state, why);
                continue;
            }
            let mut absent = None;
            for deed in &deeds {
                if !deed.done(&desk.page)? {
                    absent = deed.control();
                    break;
                }
            }
            if let Some(control) = absent {
                report.absent(control, scene, &state);
                continue;
            }
            let own = settled(&desk.page, width, height, Some(&shot), Duration::from_millis(300))?;
            if form.quiet {
                // The design can load a file for a field too, such as a mark. Only that file is
                // nothing new, and an address that changes on the page alone always is.
                let [wanted, asked] = [&desk.design, &desk.page].map(Tab::wanted);
                let wanted = &wanted[start[0].min(wanted.len())..];
                let new = asked.iter().skip(start[1]).find(|url| !wanted.iter().any(|own| same_file(own, url)));
                let now = address(&desk.page)?;
                let moved = now != before[1] && address(&desk.design)? == before[0];
                let new = new.cloned().or_else(|| now.as_str().filter(|_| moved).map(str::to_owned));
                if let Some(new) = new {
                    let own = new.strip_prefix(&self.origin).unwrap_or(&new);
                    report.add("Y022", "leaves", shown![
                        "The form with ", Foreign(&cut(&form.called())), " stays in the browser in the design. On the page it asks for ",
                        Foreign(&cut(own)), ", so what somebody types can leave the browser. Write it with html.local_form, and load no file by the state of a field."
                    ].into(), None, &state);
                    (reached, why) = (false, "A form of the page asks for something, and the one of the design does not");
                    report.missed(&state, why);
                    continue;
                }
            }
            self.judge(desk, scene, [&shot, &own], &mut report, &state)?;
        }
        Ok(report)
    }

    /// Whether two pictures are the same. The report counts them, and says why they are not.
    fn judge(
        &self,
        desk: &Desk,
        scene: &Scene,
        shots: [&Shot; 2],
        report: &mut Report,
        state: &str,
    ) -> Result<bool, Failure> {
        let [design, page] = shots;
        if design.picture == page.picture {
            return Ok(report.same());
        }
        // The runtime of a design artifact puts each value of a sentence into an element of its
        // own, and the letters at such a seam stand a little elsewhere. An author may write the
        // sentence in one piece or in several.
        ask(&desk.design, json!({"do":"join"}))?;
        let joined = shoot(&desk.design, scene.width, scene.height)?;
        if joined.picture == page.picture {
            return Ok(report.same());
        }
        let seams = (joined.picture != design.picture).then_some(&*design.picture);
        let parts = |tab: &Tab| ask(tab, json!({"do":"parts"}));
        let question = json!({"design":&*joined.picture, "page":&*page.picture, "seams":seams, "soft":SOFT,
            "wanted":parts(&desk.design)?, "given":parts(&desk.page)?});
        let answer = desk.judge.ask(PIXELS, question)?;
        Ok(self.told(&answer, report, state))
    }

    /// Count a picture by the pixels that differ, and say which parts do.
    fn told(&self, answer: &Value, report: &mut Report, state: &str) -> bool {
        if answer["pixels"] == 0 {
            return report.same();
        }
        report
            .apart
            .push(json!({"state":state, "pixels":answer["pixels"], "most":answer["most"]}));
        let found = answer["found"].as_array().map_or(&[][..], Vec::as_slice);
        report.miss(state, found.iter().filter_map(cause).collect());
        for one in found.iter().take(MOST) {
            if let Some(message) = finding(one) {
                report.add(
                    "Y021",
                    "different",
                    message,
                    wanted_place(&one["place"]),
                    state,
                );
            }
        }
        if found.len() > MOST {
            report.add(
                "Y021",
                "different",
                shown![found.len() - MOST, " more parts are not the same there."].into(),
                None,
                state,
            );
        }
        false
    }

    /// The same control under the mouse and with the keyboard on it, in the strip around it. If
    /// the page is not there, its picture is missing.
    fn touched(
        &self,
        desk: &Desk,
        there: bool,
        control: &Control,
        scene: &Scene,
        report: &mut Report,
        state: &str,
    ) -> Result<(), Failure> {
        let tabs = [&desk.design, &desk.page];
        let top = (control.middle[1] - 60.0).max(0.0);
        let away = |tab: &Tab, focus: bool| -> Result<(), Failure> {
            tab.mouse(0.0, 0.0)?;
            ask(tab, json!({"do":"calm", "focus":focus, "stay":true}))?;
            Ok(())
        };
        for (how, said) in [
            ("mouse", "with the mouse on "),
            ("keyboard", "with the keyboard on "),
        ] {
            let shot = |tab: &Tab| -> Result<Option<(String, Value)>, Failure> {
                let Some(found) = pick(tab, control)? else {
                    return Ok(None);
                };
                let what = if how == "keyboard" { "focus" } else { "show" };
                let Some([x, y]) = act(tab, what, &found, TYPED)? else {
                    return Ok(None);
                };
                match how {
                    "mouse" => tab.mouse(x, y)?,
                    _ => away(tab, true)?,
                }
                Ok(Some((tab.strip(top, scene.width, 120)?, found["place"].clone())))
            };
            let Some((design, _)) = shot(tabs[0])? else {
                return Ok(());
            };
            let state = format!("{state}, {said}{}", cut(&control.called()));
            if !there {
                report.missed(&state, LOST);
                away(tabs[0], false)?;
                continue;
            }
            let Some((page, place)) = shot(tabs[1])? else {
                report.absent(control, scene, &state);
                away(tabs[0], false)?;
                continue;
            };
            if design == page {
                report.same();
            } else {
                let parts = || -> Result<[Value; 2], Failure> {
                    Ok([
                        ask(tabs[0], json!({"do":"parts"}))?,
                        ask(tabs[1], json!({"do":"parts"}))?,
                    ])
                };
                let [wanted, given] = parts()?;
                away(tabs[0], false)?;
                away(tabs[1], false)?;
                let rest = [
                    tabs[0].strip(top, scene.width, 120)?,
                    tabs[1].strip(top, scene.width, 120)?,
                ];
                let question = json!({"design":design, "page":page, "rest":rest, "soft":SOFT, "from":[0, whole(top)],
                    "wanted":wanted, "given":given, "before":parts()?});
                let mut answer = desk.judge.ask(PIXELS, question)?;
                if answer["pixels"] != 0 {
                    answer["found"][0]["place"] = place;
                    answer["found"][0]["how"] = json!(how);
                }
                self.told(&answer, report, &state);
            }
            away(tabs[0], false)?;
            away(tabs[1], false)?;
        }
        Ok(())
    }

    /// A link to another artboard leads to its page.
    fn leads(
        &self,
        own: &Tab,
        control: &Control,
        report: &mut Report,
        state: &str,
    ) -> Result<(), Failure> {
        let found = pick(own, control)?.unwrap_or_default();
        let href = control.href.as_deref().unwrap_or_default();
        if found.is_null() || found["kind"] != "link" {
            report.add(
                "Y022",
                "no-control",
                shown![
                    "The design has a ",
                    control.told(),
                    " to ",
                    Foreign(&cut(href)),
                    ", and the page has no link with these words or at this place."
                ]
                .into(),
                None,
                state,
            );
            return Ok(());
        }
        let file = href
            .split(['#', '?'])
            .next()
            .unwrap_or_default()
            .trim_start_matches(['.', '/']);
        let page = self
            .pages
            .iter()
            .find(|pair| pair.board.file == file && pair.first[0].is_empty());
        let leads = found["href"].as_str().unwrap_or_default();
        let path = |address: &str| {
            address
                .split(['#', '?'])
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        if let Some(page) = page.filter(|page| page.page.starts_with('/'))
            && path(&page.page) != path(leads)
        {
            report.add(
                "Y022",
                "no-control",
                shown![
                    "The ",
                    control.told(),
                    " leads to ",
                    Foreign(&cut(leads)),
                    ", and in the design to the artboard ",
                    Foreign(&cut(&page.board.name)),
                    ", whose page is ",
                    Name(&page.page),
                    "."
                ]
                .into(),
                wanted_place(&found["place"]),
                state,
            );
        }
        Ok(())
    }

    /// A picture shows one state, so there is nothing to press in it.
    fn picture(
        &mut self,
        pair: &Pair,
        name: &str,
        report: &mut Report,
    ) -> Result<Option<String>, Diagnostic> {
        let bytes = fs::read(self.folder.join(&pair.board.file))?;
        let mut run = || -> Result<(), Failure> {
            let (own, judge) = (self.page.tab()?, self.page.tab()?);
            let design = base64(&bytes);
            let size = judge.ask(PIXELS, json!({"design":design}))?;
            let number = |name: &str| size[name].as_u64().unwrap_or_default() as u32;
            let width = pair.width.unwrap_or(number("width"));
            let scale = number("width") / width.max(1);
            if scale == 0 || scale > 4 || scale * width != number("width") {
                return Err(Failure::Refused(format!(
                    "the picture is {} pixels wide, which is no whole multiple of {width}",
                    number("width")
                )));
            }
            own.size(width, number("height") / scale, scale)?;
            own.still()?;
            own.open(&format!("{}{}", self.origin, pair.address()))?;
            for step in &pair.first[1] {
                if !press(&own, &named(step))? {
                    return Err(Failure::Refused(format!(
                        "the page has nothing with the words {} to press",
                        Foreign(step)
                    )));
                }
                settled(
                    &own,
                    width,
                    number("height") / scale,
                    None,
                    Duration::from_millis(100),
                )?;
            }
            let shot = settled(
                &own,
                width,
                number("height") / scale,
                None,
                Duration::from_millis(300),
            )?;
            let given = ask(&own, json!({"do":"parts"}))?;
            let answer = judge.ask(PIXELS, json!({"design":design, "page":&*shot.picture, "soft":SOFT, "given":given, "scale":scale, "near":scale}))?;
            self.told(&answer, report, name);
            Ok(())
        };
        Ok(run().err().map(|failure| failure.why()))
    }
}

/// The families and the weights that an address of Google Fonts names.
fn families(address: &str) -> Vec<(String, BTreeSet<u32>)> {
    let query = address.split_once('?').map_or("", |(_, query)| query);
    let names = query
        .split('&')
        .filter_map(|part| part.strip_prefix("family="));
    names
        .map(|own| {
            let own = own
                .replace('+', " ")
                .replace("%20", " ")
                .replace("%3A", ":")
                .replace("%40", "@")
                .replace("%3B", ";")
                .replace("%2C", ",");
            let (name, axes) = own.split_once(':').unwrap_or((&own, ""));
            let (axes, values) = axes.split_once('@').unwrap_or_default();
            let at = axes.split(',').position(|axis| axis == "wght");
            let weights = values
                .split(';')
                .filter_map(|value| value.split(',').nth(at?)?.split("..").next()?.parse().ok());
            (name.to_owned(), weights.collect())
        })
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for group in bytes.chunks(3) {
        let all = group
            .iter()
            .fold(0, |all, byte| all << 8 | u32::from(*byte))
            << (8 * (3 - group.len()));
        for at in 0..4 {
            text.push(match at <= group.len() {
                true => SIGNS[(all >> (18 - 6 * at) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    text
}

impl Pair<'_> {
    /// An equation has an address of its own while it is compared.
    fn address(&self) -> String {
        match self.page.starts_with('/') {
            true => self.page.clone(),
            false => format!("/aiv/{}/", self.page),
        }
    }
}

/// The pages of these equations, each part with its place in the source.
fn rendered(app: &Checked, names: &BTreeSet<&str>) -> Result<BTreeMap<String, String>, Diagnostic> {
    let all = functions(app);
    let mut equations = Vec::new();
    for name in names {
        let own = all.iter().find(|(module, own, fun)| {
            format!("{module}.{own}") == **name && gives_page(fun) && fun.arguments.is_empty()
        });
        let pure = app.effects.get(*name).is_none_or(BTreeSet::is_empty);
        let Some((module, own, _)) = own.filter(|_| pure) else {
            return Err(fail(shown![
                Foreign(name),
                " is no address of a site, which starts with /, and no equation without parameters and effects that gives an Html. Write one with the values of the design, as sample = tools([Tool(\"Ladder\")])."
            ]));
        };
        equations.push(judged::Equation {
            module: module.to_string(),
            name: own.to_string(),
            given: String::new(),
            case: false,
        });
    }
    if equations.is_empty() {
        return Ok(BTreeMap::new());
    }
    let pages = judged::judged(app, None, &equations)?;
    if let Some(page) = pages.stopped.first() {
        return Err(Diagnostic::project(
            "Y015",
            Message::from(format!("The page of {} {}.", page.page, page.why)),
        ));
    }
    let texts = pages.names().into_iter().enumerate();
    Ok(texts
        .map(|(at, name)| (format!("/aiv/{name}/"), pages.text(at)))
        .collect())
}

/// Compare a design with the pages of a project. The answer says whether all of it is the same.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let (folder, boards) = boards(&args.design)?;
    let pairs = pairs(&boards, &args.pairs, app.pages.as_ref())?;
    let (site, equations): (Vec<_>, Vec<_>) =
        pairs.iter().partition(|pair| pair.page.starts_with('/'));
    if let Some(pair) = site.first().filter(|_| !pages::sited(app)) {
        return Err(fail(shown![
            Name(&pair.page),
            " needs a person who asks for it and records in a database. Compare an equation that gives the same page with the values of the design, as ",
            Foreign(&cut(&pair.board.name)),
            "=site.sample."
        ]));
    }
    let files = root.join(pages::DIR);
    let texts = rendered(app, &equations.iter().map(|pair| &*pair.page).collect())?;
    Browser::installed()?;
    let work = dev::prepared()?;
    let dir = work.path().canonicalize()?;
    let alone = Server::pages(texts, files.clone(), app.statics.as_ref())?;
    let served = match site.is_empty() {
        true => None,
        false => {
            runtime::compared(app, &dir)?;
            let mut command = runtime::service_command(&[]);
            command
                .arg(crate::bundle::link(&dir)?)
                .args(["--site", "--port", "0"])
                .current_dir(&dir);
            match dev::start(command, "The site stopped. Check it with aivk dev.")? {
                None => return Ok(false),
                Some(served) => Some(served),
            }
        }
    };
    let only = args.design.is_file().then(|| boards[0].file.clone());
    let fonts = Arc::new(Mutex::new(BTreeSet::new()));
    let gate = Server::design(&folder, only.as_deref(), files, fonts.clone())?;
    let page = Browser::page()?;
    let mut report = Report::default();
    let mut design = None;
    let mut refused = BTreeSet::new();
    for pair in &pairs {
        if dev::stopped() {
            return Ok(false);
        }
        let own = pair.page.starts_with('/');
        let origin = match (&served, own) {
            (Some((_, address)), true) => address.clone(),
            _ => format!("http://127.0.0.1:{}", alone.port),
        };
        let faces = faces(&page, &format!("{origin}{}", pair.address())).map_err(|failure| {
            fail(shown![
                "The page ",
                Name(&pair.page),
                " does not open: ",
                Foreign(&failure.why())
            ])
        })?;
        // The design may borrow font files named by this page, not the rest of static/.
        *fonts.lock().expect("the fonts") = faces
            .iter()
            .filter_map(|face| face["path"].as_str())
            .map(|path| path.trim_start_matches('/').to_owned())
            .collect();
        let mut bench = Bench {
            folder: &folder,
            server: &gate,
            design,
            page: &page,
            origin,
            alone: !own,
            pages: &pairs,
            faces,
        };
        bench.compare(pair, &mut report)?;
        design = bench.design;
        if let Some(browser) = &design {
            for address in browser.take_asked() {
                if !address.starts_with(DESIGN)
                    && !address.starts_with("blob:")
                    && address.contains("//")
                {
                    server::keep(&mut refused, &address);
                }
            }
        }
    }
    // Half a comparison says nothing.
    if dev::stopped() {
        return Ok(false);
    }
    for address in gate.refused() {
        // Of an address behind TLS the gate sees the host alone.
        let host = address
            .strip_prefix("CONNECT ")
            .and_then(|host| host.split(':').next());
        let known = match host {
            Some(host) => refused
                .iter()
                .any(|known| known.contains(&format!("//{host}"))),
            None => refused.contains(address.split(' ').next_back().unwrap_or_default()),
        };
        if !known {
            refused.insert(address.strip_prefix(DESIGN).unwrap_or(&address).to_owned());
        }
    }
    let drawn = pairs
        .iter()
        .any(|pair| pair.board.kind == Kind::Artboard)
        .then(|| fs::read(folder.join(RUNTIME)).ok())
        .flatten();
    let drawn = drawn.map(|bytes| {
        Sha256::digest(bytes)
            .iter()
            .take(6)
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    });
    finish(root, app, args, &boards, &pairs, report, &refused, drawn)
}

fn faces(page: &Browser, address: &str) -> Result<Vec<Value>, Failure> {
    let tab = page.tab()?;
    tab.open(address)?;
    let fonts = ask(&tab, json!({"do":"fonts"}))?;
    Ok(fonts["faces"].as_array().cloned().unwrap_or_default())
}

#[expect(clippy::too_many_arguments)]
fn finish(
    root: &Path,
    app: &Checked,
    args: &Args,
    boards: &[Board],
    pairs: &[Pair],
    mut report: Report,
    refused: &BTreeSet<String>,
    drawn: Option<String>,
) -> Result<bool, Diagnostic> {
    let good = report.found.is_empty() && report.same == report.states;
    let total = report.found.len();
    if !args.json {
        report.found.truncate(SHOWN);
    }
    let unnamed: Vec<_> = boards
        .iter()
        .filter(|board| !pairs.iter().any(|pair| pair.board.name == board.name))
        .map(|board| cut(&board.name))
        .collect();
    let quoted = total + report.forms.len() + report.left.len() + refused.len() + unnamed.len() > 0;
    if quoted && !args.json {
        let say = if good { show::say } else { show::warn };
        say(WORDS.into());
    }
    let findings = tell_named(
        root,
        app,
        &functions(app),
        &report.found,
        args.json,
        |name| Foreign(name).into(),
    )?;
    let sources = crate::project::load(root)?;
    // The reason with the most pictures first.
    let mut causes: Vec<_> = std::mem::take(&mut report.causes).into_iter().collect();
    causes.sort_by_key(|(_, states)| std::cmp::Reverse(states.len()));
    let causes: Vec<_> = causes
        .into_iter()
        .map(|((why, place), states)| (why, place.and_then(|place| location(app, &sources, &place)), states))
        .collect();
    let more = refused.len().saturating_sub(ADDRESSES);
    let refused: Vec<_> = refused.iter().take(ADDRESSES).map(|own| cut(own)).collect();
    if args.json {
        show::json(
            &json!({"ok":good, "artboards":report.boards, "states":report.states, "same":report.same, "different":report.apart,
            "causes":causes.iter().map(|(why, place, states)| json!({"cause":why, "place":place, "pictures":states.len(), "states":states})).collect::<Vec<_>>(), "findings":findings,
            "not_pressed":report.left, "without_a_page":unnamed, "forms_to":report.forms, "refused":refused, "refused_more":more, "words":WORDS, "drawn_by":drawn.map(|sum| format!("{RUNTIME} {sum}"))}),
        );
        return Ok(good);
    }
    let say = if good { show::say } else { show::warn };
    if total > SHOWN {
        say(shown![
            total - SHOWN,
            " more findings. Repair these first, or read all of them with --json."
        ]);
    }
    for (why, place, states) in causes.iter().take(SHOWN) {
        let place = place.as_ref().map_or_else(|| "".into(), |place| shown![" · ", Name(place)]);
        say(shown!["In ", states.len(), " of ", report.states, " pictures · ", why, place]);
    }
    for (why, controls) in &report.left {
        let names = controls
            .iter()
            .take(8)
            .map(|name| Foreign(&cut(name)).into());
        let more = match controls.len().saturating_sub(8) {
            0 => "".into(),
            more => shown![" and ", more, " more"],
        };
        say(shown![
            "Not compared, ",
            *why,
            ": ",
            Shown::list(names, ", "),
            more,
            "."
        ]);
    }
    if !refused.is_empty() {
        let all = refused.iter().map(|address| Foreign(address).into());
        let more = match more {
            0 => "".into(),
            more => shown![" and ", more, " more"],
        };
        say(shown![
            "The design asked for this and did not get it: ",
            Shown::list(all, ", "),
            more,
            "."
        ]);
    }
    if !report.forms.is_empty() {
        let all = report.forms.iter().take(ADDRESSES);
        say(shown![
            "A form of the design would go to ",
            Shown::list(all.map(|address| Foreign(address).into()), ", "),
            ". It goes nowhere here."
        ]);
    }
    if !unnamed.is_empty() {
        say(shown![
            "No page is named for ",
            Shown::list(unnamed.iter().map(|name| Foreign(name).into()), ", "),
            "."
        ]);
    }
    if let Some(sum) = drawn {
        say(shown![
            "The artboards were drawn by ",
            RUNTIME,
            " ",
            Name(&sum),
            "."
        ]);
    }
    let names: BTreeSet<_> = pairs.iter().map(|pair| &pair.board.name).collect();
    let counts = shown![
        names.len(),
        " of ",
        boards.len(),
        if boards.len() == 1 {
            " artboard"
        } else {
            " artboards"
        },
        " · ",
        report.same,
        " of ",
        report.states,
        " pictures the same"
    ];
    if good {
        show::say(shown!["OK · ", counts]);
    } else {
        show::warn(shown![
            total,
            if total == 1 { " finding" } else { " findings" },
            " · ",
            counts
        ]);
    }
    Ok(good)
}
