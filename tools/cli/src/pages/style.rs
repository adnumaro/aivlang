//! A project names each look. The Kit asks its dress for every one, even one no page uses.
use super::css::{SHEET, condition, declarations};
use crate::{Diagnostic, backend, project::Checked, runtime, web::exported};
use aiv_core::{erlang::escape_erlang_existing_name, strings::to_snake_case, type_::collapse_links};
use aiv_transition::{CONTRAST, DesignLimits, Looks, form::{self, quote}, show::{Name, Shown}, shown};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write, fs};

#[derive(Clone)]
pub(crate) struct Design {
    function: String,
    names: Vec<String>,
    pub(crate) pairs: Vec<Pair>,
    /// The module of the dress and its place there, for a finding about one of its rows.
    #[cfg_attr(not(feature = "server"), allow(dead_code))]
    pub(crate) place: (String, u32),
    /// What only a browser can judge.
    #[cfg_attr(not(feature = "server"), allow(dead_code))]
    pub(crate) own: Vec<Own>,
}

/// A declaration of a look as its author wrote it, or a condition, which has no value.
#[derive(Clone, Serialize)]
pub(crate) struct Own {
    pub(crate) look: String,
    /// The style that it stands in, such as Css.
    pub(crate) style: &'static str,
    pub(crate) name: String,
    pub(crate) value: String,
}

#[derive(Clone, Serialize)]
pub(crate) struct Pair {
    look: String,
    /// The condition of each When around the pair, with a space between two.
    #[serde(skip_serializing_if = "String::is_empty")]
    when: String,
    dark: bool,
    fill: String,
    text: String,
    ratio: f64,
}

impl Pair {
    pub(crate) fn line(&self) -> Shown {
        let variant = if self.dark { " (dark)" } else { "" };
        let when = if self.when.is_empty() { "".into() } else { shown![" ", quote(&self.when)] };
        let ratio = if self.ratio < 1.005 { self.ratio.to_string() } else { format!("{:.2}", self.ratio) };
        shown!["Contrast · ", Name(&self.look), when, variant, " · ", Name(&self.text), " on ", Name(&self.fill), " · ", Name(&format!("{ratio}:1"))]
    }
}

pub(super) fn check(app: &Checked, form: &Looks) -> Result<Design, Diagnostic> {
    let file = form::LOOKS.place(&form.module, form::file::AIVF);
    let fail = |why: String| Diagnostic::project("H015", format!("{file} · {why}"));
    let Some(looks) = app.modules.get(&form.module).and_then(|own| super::declared(own, "Look")) else {
        return Err(fail(format!("Write the type Look in src/{}.aivl, as Look = Card | Gallery.", form.module)));
    };
    let mut names = Vec::new();
    for one in &looks.constructors {
        if !one.arguments.is_empty() {
            let why = format!("The Kit lists every Look. Give {} no fields, or write one constructor for each choice.", one.name);
            return Err(Diagnostic::at("H015", &form.module, one.location.start, why));
        }
        names.push(one.name.to_string());
    }
    let function = &form.dress;
    let (module, name) = function.split_once('.').expect("a judged name");
    let Some(own) = exported(app, module, name) else {
        return Err(fail(format!("dress · {module} exports no {name}.")).unapproved(&["modules", module, "exports", name]));
    };
    let takes = matches!(&own.arguments[..], [arg] if arg.type_.named_type_name().is_some_and(|(m, t)| m == form.module && t == "Look"));
    let item = collapse_links(own.return_type.clone()).list_type();
    let gives = item.is_some_and(|item| item.named_type_name().is_some_and(|(m, t)| m == "aiv/style" && t == "Style"));
    let at = own.name.as_ref().map_or(0, |(span, _)| span.start);
    if !takes || !gives || !app.effects.get(function).is_some_and(|row| row.is_empty()) {
        let why = format!("{function} must take the Look of {}, give a List(Style) of aiv/style and have no effects.", form.module);
        return Err(Diagnostic::at("H015", module, at, why));
    }
    Ok(Design { function: function.clone(), names, pairs: Vec::new(), place: (module.to_owned(), at), own: Vec::new() })
}

/// What OTP writes for each choice of aiv/style.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Style {
    On(String, String, Option<(String, String)>),
    Bold,
    Padding(f64),
    Round(f64),
    Row(f64),
    Grid(f64, f64),
    Scroll,
    Css(String),
    When(String, Vec<Style>),
    Moves(String, Vec<(String, Vec<Style>)>),
    Face(String),
}

impl Style {
    fn when(&self) -> Option<(&str, &[Style])> {
        match self {
            Style::When(when, then) => Some((when, then)),
            _ => None,
        }
    }

    /// Whether this sets a pair, also under a condition.
    fn paints(&self) -> bool {
        matches!(self, Style::On(..)) || self.when().is_some_and(|(_, then)| then.iter().any(Style::paints))
    }

    /// The declarations that the author wrote, once the row has passed.
    fn own(&self) -> Option<(&'static str, Vec<(String, String)>)> {
        match self {
            Style::Css(text) => Some(("Css", declarations(text).ok()?)),
            Style::Face(text) => Some(("Face", declarations(text).ok()?)),
            Style::Moves(how, _) => Some(("Moves", vec![("animation".into(), how.clone())])),
            _ => None,
        }
    }

    fn written(&self) -> String {
        self.own().into_iter().flat_map(|(_, all)| all).map(|(name, value)| format!(" {name}: {value};")).collect()
    }

    /// The rows inside this one.
    fn inner(&self) -> Vec<&[Style]> {
        match self {
            Style::When(_, then) => vec![then],
            Style::Moves(_, steps) => steps.iter().map(|(_, row)| &row[..]).collect(),
            _ => Vec::new(),
        }
    }
}

/// Evaluate all the rows in one process with the time and memory limits of a view.
fn read(app: &Checked, design: &Design) -> Result<String, Diagnostic> {
    let (module, name) = design.function.split_once('.').expect("a judged name");
    let module = backend::beam_name(module);
    let name = escape_erlang_existing_name(name);
    let tags: Vec<_> = design.names.iter().map(|one| format!("'{}'", to_snake_case(one))).collect();
    let body = format!(r#"Result = judged(fun() ->
        Show = fun
            Each({{on, {{colors, F, T, Night}}}}) ->
                Dark = case Night of one_pair -> null; {{dark, A, B}} -> [A, B] end,
                #{{on => [F, T, Dark]}};
            Each({{grid, Least, Gap}}) -> #{{grid => [Least, Gap]}};
            Each({{'when', When, Row}}) -> #{{'when' => [When, [Each(S) || S <- Row]]}};
            Each({{moves, How, Steps}}) -> #{{moves => [How, [[At, [Each(S) || S <- Row]] || {{At, Row}} <- Steps]]}};
            Each({{Kind, Value}}) -> #{{Kind => Value}};
            Each(bold) -> bold;
            Each(scroll) -> scroll
        end,
        json:encode([[Show(S) || S <- '{module}':{name}(Tag)] || Tag <- [{}]])
    end),
    ok = case Result of
        {{failed, Why, _}} -> file:write_file("stopped", atom_to_binary(Why));
        Data -> file:write_file("looks.json", Data)
    end"#, tags.join(","));
    let dir = runtime::judged(app, &body, &Default::default())?;
    if let Ok(reason) = fs::read_to_string(dir.path().join("stopped")) {
        let why = format!("{} stopped ({reason}). Make sure the dress gives a short list for every Look.", design.function);
        return Err(Diagnostic::project("H015", why));
    }
    Ok(fs::read_to_string(dir.path().join("looks.json"))?)
}

/// Where a row holds. Each When around it says more.
#[derive(Clone, Default)]
struct Place {
    when: String,
    /// An On shows here, from this row or from one around it.
    painted: bool,
    /// Only on a button that is out of use, whose text needs no contrast.
    unused: bool,
}

/// Check the values, including those for a dark theme, before using any of them.
fn validate(design: &Design, limits: &DesignLimits, rows: &[Vec<Style>]) -> Result<Vec<Pair>, Diagnostic> {
    if design.names.len() != rows.len() {
        return Err(Diagnostic::project("H015", "The Kit did not read a row for every Look. Report this with the project."));
    }
    let mut pairs = Vec::new();
    for (look, row) in design.names.iter().zip(rows) {
        judge(look, limits, row, &Place::default(), &mut pairs)
            .map_err(|why| Diagnostic::project("H015", format!("{} · {look} · {why}", design.function)))?;
    }
    Ok(pairs)
}

fn judge(look: &str, limits: &DesignLimits, row: &[Style], place: &Place, pairs: &mut Vec<Pair>) -> Result<(), String> {
    let length = |field: &str, value, min, max| {
        if (min..=max).contains(&value) { return Ok(()) }
        Err(format!("Give {field} a length from {min} to {max} rem."))
    };
    let pair = |dark, fill: &str, text: &str| {
        let side = if dark { "dark " } else { "" };
        let light = |field, color: &str| luminance(color).ok_or_else(|| {
            format!("Write the {side}{field} as # and six hexadecimal digits, as in \"#17324d\".")
        });
        let (a, b) = (light("fill", fill)?, light("text", text)?);
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        if !place.unused && fill.eq_ignore_ascii_case(text) {
            return Err(format!("The {side}text and fill are both {fill} (contrast 1:1). Change the text or fill color."));
        }
        if !place.unused && !limits.allow(text, fill, ratio) {
            let repair = repair(text, fill, limits.contrast);
            return Err(format!("The {side}text {text} on {fill} has a contrast of {}:1, and a text needs {}:1. {repair}", cut(ratio), limits.contrast));
        }
        Ok(Pair { look: look.to_owned(), when: place.when.clone(), dark, fill: fill.to_owned(), text: text.to_owned(), ratio })
    };
    let painted = place.painted || row.iter().any(|choice| matches!(choice, Style::On(..)));
    let mut seen = BTreeSet::new();
    for choice in row {
        let field = match choice {
            Style::On(fill, text, night) => {
                pairs.push(pair(false, fill, text)?);
                if let Some((fill, text)) = night {
                    pairs.push(pair(true, fill, text)?);
                }
                "On"
            }
            Style::Bold => "Bold",
            Style::Scroll => "Scroll",
            Style::Padding(n) => { length("Padding", *n, 0.0, 8.0)?; "Padding" }
            Style::Round(n) => { length("Round", *n, 0.0, 4.0)?; "Round" }
            Style::Row(gap) => { length("Row", *gap, 0.0, 8.0)?; "Row or Grid" }
            Style::Grid(least, gap) => {
                length("Grid least", *least, 8.0, 90.0)?;
                length("Grid gap", *gap, 0.0, 8.0)?;
                "Row or Grid"
            }
            Style::Css(text) => {
                // The measured pair has to be the one that shows.
                let paint = |name: &String| ["all", "color", "background", "background-color", "-webkit-text-fill-color"].iter().any(|own| name.eq_ignore_ascii_case(own));
                if let Some((name, _)) = declarations(text)?.iter().find(|(name, _)| painted && paint(name)) {
                    return Err(format!("On gives this look its colors, and the Kit measures them. Take {name} out of Css and say both colors in an On here, or take On out of the look."));
                }
                "Css"
            }
            Style::Moves(how, steps) => {
                if !matches!(declarations(&format!("animation: {how}")).as_deref(), Ok([_])) {
                    return Err(format!("{} says not how long something moves. Write it as in Moves(\"200ms ease-out\", [...]).", quote(how)));
                }
                if steps.is_empty() {
                    return Err("Moves has no step. Give it one, as #(\"from\", [Css(\"opacity: 0\")]).".into());
                }
                for (at, then) in steps {
                    let part = |one: &str| one.strip_suffix('%').and_then(|n| n.parse::<f64>().ok()).is_some_and(|n| (0.0..=100.0).contains(&n));
                    if !at.split(',').map(str::trim).all(|one| matches!(one, "from" | "to") || part(one)) {
                        return Err(format!("{} is no step of Moves. Write \"from\", \"to\" or a part as \"50%\".", quote(at)));
                    }
                    if then.is_empty() || then.iter().any(|choice| matches!(choice, Style::When(..) | Style::Moves(..) | Style::Face(_))) {
                        return Err(format!("The step {} of Moves takes at least one style, and no When, Moves or Face.", quote(at)));
                    }
                    let inner = Place { when: format!("{} {at}", place.when).trim_start().to_owned(), painted, unused: place.unused };
                    judge(look, limits, then, &inner, pairs).map_err(|why| format!("Moves, {at} · {why}"))?;
                }
                "Moves"
            }
            Style::Face(text) => {
                let own = declarations(text)?;
                let has = |name: &str| own.iter().any(|(own, _)| own.eq_ignore_ascii_case(name));
                if !has("font-family") || !has("src") {
                    return Err("Face names a font and its file, as \"font-family: Archivo; src: url('/archivo.woff2')\".".into());
                }
                continue;
            }
            // They follow the rest of the row.
            Style::When(..) => continue,
        };
        if !seen.insert(field) {
            return Err(format!("Keep only one {field} in this row."));
        }
    }
    let mut conditions = BTreeSet::new();
    for (when, then) in row.iter().filter_map(Style::when) {
        let outside = condition(when)?;
        let shown = quote(when);
        if then.is_empty() {
            return Err(format!("When({shown}) has no style. Give it one, or take it out."));
        }
        if !conditions.insert(when) {
            return Err(format!("Keep only one When({shown}) in this row."));
        }
        let inner = Place {
            when: format!("{} {when}", place.when).trim_start().to_owned(),
            // What ::before draws has colors of its own.
            painted: painted && !outside.contains("::"),
            unused: place.unused || outside.contains(":disabled"),
        };
        judge(look, limits, then, &inner, pairs).map_err(|why| format!("When({shown}) · {why}"))?;
    }
    Ok(())
}

/// The same checked rows give both the measurements and the file served by the site.
pub(crate) fn prepare_styles(app: &mut Checked, files: &mut super::Files, reuse: bool) -> Result<(), Diagnostic> {
    let Some(design) = app.pages.as_ref().and_then(|site| site.looks.as_ref()) else { return Ok(()) };
    // The dress takes only a finite tag and has no effects. Keep its original
    // JSON so cache hits and misses parse numbers in exactly the same way.
    let key = reuse.then(|| runtime::shape_id(&serde_json::json!([
        "dress/v1", env!("AIV_KIT_SOURCES"), app.manifest_hash, app.files,
        design.function, design.names
    ]).to_string()));
    let saved = key.as_deref().and_then(crate::cache::record::<Vec<Vec<Style>>>);
    let mut fresh = None;
    let rows = match saved {
        Some(rows) => rows,
        None => {
            let text = read(app, design)?;
            let rows = serde_json::from_str(&text).map_err(|_| {
                Diagnostic::project("H015", "The Kit could not read the styles it wrote. Report this with the project.")
            })?;
            fresh = Some(text);
            rows
        }
    };
    let pairs = validate(design, &app.design, &rows)?;
    let mut own = Vec::new();
    for (look, row) in design.names.iter().zip(&rows) {
        let mut open = vec![(String::new(), &row[..])];
        while let Some((part, row)) = open.pop() {
            for choice in row {
                if let Style::Css(text) | Style::Face(text) | Style::Moves(text, _) = choice
                    && let Some((_, why)) = files.refused(SHEET, text)
                {
                    return Err(Diagnostic::project("H008", shown![Name(&design.function), " · ", Name(look), " · ", why]));
                }
                let mut note = |style, name, value| own.push(Own { look: look.clone(), style, name, value });
                if let Some((style, all)) = choice.own() {
                    all.into_iter().for_each(|(name, value)| note(style, name, value));
                }
                let mut part = part.clone();
                if let Some((when, _)) = choice.when() {
                    // A browser takes a state only with the part before it.
                    let screen = when.starts_with("@media ");
                    let whole = if screen { when.to_owned() } else { format!("{part}{when}") };
                    note("When", whole.clone(), String::new());
                    if !screen {
                        part = whole;
                    }
                }
                open.extend(choice.inner().into_iter().map(|then| (part.clone(), then)));
            }
        }
    }
    files.stylesheet(sheet(design, &rows))?;
    if let (Some(key), Some(text)) = (key, fresh) {
        crate::cache::save_record(&key, &text);
    }
    let design = app.pages.as_mut().and_then(|site| site.looks.as_mut()).expect("the design above");
    design.pairs = pairs;
    design.own = own;
    Ok(())
}

/// Keep all declarations scoped to their look.
fn sheet(design: &Design, rows: &[Vec<Style>]) -> String {
    // Several looks can name one font, and a browser needs each of them once.
    let (mut text, mut open) = (String::new(), rows.iter().rev().map(|row| &row[..]).collect::<Vec<_>>());
    let mut faces = BTreeSet::new();
    while let Some(row) = open.pop() {
        for choice in row {
            open.extend(choice.inner());
            if matches!(choice, Style::Face(_)) && faces.insert(choice.written()) {
                writeln!(text, "@font-face {{{} }}", choice.written()).unwrap();
            }
        }
    }
    for (name, row) in design.names.iter().zip(rows) {
        if row.is_empty() {
            continue;
        }
        let selector = format!(".aiv-look-{}", super::word(name));
        // Let Bold and the site's own rules take precedence over the inherited font.
        writeln!(text, ":where(button, input, select, textarea):where({selector}) {{ font: inherit; }}").unwrap();
        // Override the browser's link colors without outranking a link's own look or the site's CSS.
        if row.iter().any(Style::paints) {
            writeln!(text, ":where({selector} a) {{ color: inherit; }}").unwrap();
        }
        rules(&mut text, &selector, &[], row);
    }
    text
}

/// The rule of this row, the one for its second pair, the one for its steps and those of each
/// When, in this order. So a condition wins over what it narrows, also in a dark theme.
fn rules(text: &mut String, selector: &str, screens: &[&str], row: &[Style]) {
    let block = |text: &mut String, screens: &[&str], own: &str| {
        for screen in screens {
            writeln!(text, "@media {screen} {{").unwrap();
        }
        let indent = if screens.is_empty() { "" } else { "  " };
        writeln!(text, "{indent}{selector} {{{own} }}").unwrap();
        text.extend(screens.iter().map(|_| "}\n"));
    };
    let own = said(row);
    if !own.is_empty() {
        block(text, screens, &own);
    }
    for choice in row {
        if let Style::On(_, _, Some((fill, ink))) = choice {
            block(text, &[screens, &["(prefers-color-scheme: dark)"]].concat(), &format!(" background-color: {fill}; color: {ink};"));
        }
    }
    for choice in row {
        if let Style::Moves(how, steps) = choice {
            let name = format!("aiv-moves-{}", text.matches("@keyframes ").count() + 1);
            writeln!(text, "@keyframes {name} {{").unwrap();
            for (at, then) in steps {
                writeln!(text, "  {at} {{{} }}", said(then)).unwrap();
            }
            text.push_str("}\n");
            block(text, &[screens, &["(prefers-reduced-motion: no-preference)"]].concat(), &format!(" animation: {how} {name};"));
        }
    }
    for (when, then) in row.iter().filter_map(Style::when) {
        match when.strip_prefix("@media ") {
            Some(screen) => rules(text, selector, &[screens, &[screen]].concat(), then),
            None => rules(text, &format!("{selector}{when}"), screens, then),
        }
    }
}

/// The declarations of a row outside any condition.
fn said(row: &[Style]) -> String {
    let mut own = String::new();
    for choice in row {
        match choice {
            Style::On(fill, ink, _) => write!(own, " background-color: {fill}; color: {ink};").unwrap(),
            Style::Bold => own.push_str(" font-weight: bold;"),
            Style::Scroll => own.push_str(" box-sizing: border-box; min-width: 0; max-width: 100%; overflow-x: auto;"),
            Style::Padding(n) => write!(own, " padding: {n}rem;").unwrap(),
            Style::Round(n) => write!(own, " border-radius: {n}rem;").unwrap(),
            Style::Row(gap) => write!(own, " display: flex; flex-wrap: wrap; gap: {gap}rem;").unwrap(),
            Style::Grid(least, gap) => write!(own, " display: grid; grid-template-columns: repeat(auto-fit, minmax(min({least}rem, 100%), 1fr)); gap: {gap}rem;").unwrap(),
            Style::Css(_) | Style::When(..) | Style::Moves(..) | Style::Face(_) => {}
        }
    }
    // What the author writes wins over what the Kit does, wherever it stands in the row.
    own.extend(row.iter().filter(|choice| matches!(choice, Style::Css(_))).map(Style::written));
    own
}

/// A ratio that is too low never looks like enough, as 4.499 would with rounding.
pub(crate) fn cut(ratio: f64) -> String {
    format!("{:.2}", (ratio * 100.0).floor() / 100.0)
}

/// What to write in place of a text that is too close to the color behind it: the same color with
/// as little black or white in it as reaches the contrast.
pub(crate) fn repair(text: &str, fill: &str, least: f64) -> String {
    let other = || "No text has that on this color. Change the color behind it.".to_owned();
    let (Some(paper), Some(ink)) = (measured_rgb(fill), measured_rgb(text)) else { return "Change the text or the color behind it.".into() };
    let behind = relative_light(paper);
    let ink = ink.map(|v| v * 255.0);
    let toward = |end: f64, step: u16| {
        let [r, g, b] = ink.map(|own| (own + (end - own) * f64::from(step) / 255.0).round() as u8);
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    let enough = |color: &String| {
        let own = luminance(color).expect("a color of six digits");
        (own.max(behind) + 0.05) / (own.min(behind) + 0.05) >= least
    };
    (1..=255).find_map(|step| [0.0, 255.0].map(|end| toward(end, step)).into_iter().find(enough))
        .map_or_else(other, |color| format!("Write {color}, the nearest shade of this text that has it, or change the color behind it."))
}

/// Report a project's stricter minimum as well as any exceptions.
pub(crate) fn contrast_settings(limits: &DesignLimits) -> Vec<Shown> {
    let mut lines = Vec::new();
    if limits.contrast != CONTRAST {
        lines.push(shown!["Contrast · aiv.toml asks for ", Name(&limits.contrast.to_string()), ":1 in place of ", Name(&CONTRAST.to_string()), ":1"]);
    }
    lines.extend(limits.low_contrast.iter().map(|pair| shown!["Contrast · aiv.toml accepts ", Name(pair)]));
    lines
}

/// A declared color must still be six hexadecimal digits.
fn luminance(color: &str) -> Option<f64> {
    hex_rgb(color).map(relative_light)
}

fn hex_rgb(color: &str) -> Option<[f64; 3]> {
    let hex = color.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some([0, 2, 4].map(|at| {
        f64::from(u8::from_str_radix(&hex[at..at + 2], 16).expect("two hex digits")) / 255.0
    }))
}

/// Chromium can report fractional channels. Keep them until choosing a replacement.
fn measured_rgb(color: &str) -> Option<[f64; 3]> {
    if let Some(rgb) = hex_rgb(color) { return Some(rgb); }
    let mut parts = color.strip_prefix("color(srgb ")?.strip_suffix(')')?.split_whitespace();
    let mut rgb = [0.0; 3];
    for channel in &mut rgb {
        *channel = parts.next()?.parse().ok()?;
        if !(0.0..=1.0).contains(channel) { return None; }
    }
    parts.next().is_none().then_some(rgb)
}

/// Relative luminance of an opaque sRGB color, after undoing the transfer function.
fn relative_light(rgb: [f64; 3]) -> f64 {
    let [red, green, blue] = rgb.map(|n| {
        if n <= 0.04045 { n / 12.92 } else { ((n + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_colors_are_for_browser_repairs_only() {
        let gray = "color(srgb 0.5 0.5 0.5)";
        assert!(luminance(gray).is_none());
        assert!(repair(gray, "#ffffff", 4.5).starts_with("Write #767676,"));
        assert!(repair("#ffffff", gray, 4.5).starts_with("Write #"));
        assert!(repair("#ffffff", gray, 21.0).starts_with("No text"));
    }

    #[test]
    fn only_the_look_with_scroll_contains_horizontal_overflow() {
        let design = Design {
            function: "brand.dress".into(),
            names: vec!["Frame".into(), "Title".into()],
            pairs: Vec::new(),
            place: Default::default(),
            own: Vec::new(),
        };
        let mut rows: Vec<Vec<Style>> =
            serde_json::from_str(r#"[[{"padding":1.0},"scroll"],["bold"]]"#).unwrap();
        assert!(validate(&design, &Default::default(), &rows).unwrap().is_empty());
        let css = sheet(&design, &rows);
        assert!(css.contains(concat!(
            ".aiv-look-frame { padding: 1rem; box-sizing: border-box; ",
            "min-width: 0; max-width: 100%; overflow-x: auto; }"
        )), "{css}");
        assert_eq!(css.matches("overflow").count(), 1);

        rows[0].push(Style::Scroll);
        let Err(error) = validate(&design, &Default::default(), &rows) else { panic!("accepted duplicate Scroll") };
        assert_eq!(error.code, "H015");
        assert!(error.message.contains("Keep only one Scroll"));
    }
}
