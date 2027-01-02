//! A project names each look. The Kit asks its dress for every one, even one no page uses.
use super::css::{SHEET, declarations};
use crate::{Diagnostic, backend, project::Checked, runtime, web::exported};
use aiv_core::{erlang::escape_erlang_existing_name, strings::to_snake_case, type_::collapse_links};
use aiv_transition::{CONTRAST, DesignLimits, Looks, form, show::{Name, Shown}, shown};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs};

#[derive(Clone)]
pub(crate) struct Design {
    function: String,
    names: Vec<String>,
    pub(crate) pairs: Vec<Pair>,
    /// The module of the dress and its place there, for a finding about one of its rows.
    #[cfg_attr(not(feature = "server"), allow(dead_code))]
    pub(crate) place: (String, u32),
    /// The declarations of every Css, each with its look, its name and its value.
    #[cfg_attr(not(feature = "server"), allow(dead_code))]
    pub(crate) own: Vec<(String, String, String)>,
}

#[derive(Clone, Serialize)]
pub(crate) struct Pair {
    look: String,
    dark: bool,
    fill: String,
    text: String,
    ratio: f64,
}

impl Pair {
    pub(crate) fn line(&self) -> Shown {
        let variant = if self.dark { " (dark)" } else { "" };
        let ratio = if self.ratio < 1.005 { self.ratio.to_string() } else { format!("{:.2}", self.ratio) };
        shown!["Contrast · ", Name(&self.look), variant, " · ", Name(&self.text), " on ", Name(&self.fill), " · ", Name(&format!("{ratio}:1"))]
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
}

impl Style {
    /// What a Css says, once the row has passed.
    fn own(&self) -> Vec<(String, String)> {
        match self {
            Style::Css(text) => declarations(text).unwrap_or_default(),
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
            ({{on, {{colors, F, T, Night}}}}) ->
                Dark = case Night of one_pair -> null; {{dark, A, B}} -> [A, B] end,
                #{{on => [F, T, Dark]}};
            ({{grid, Least, Gap}}) -> #{{grid => [Least, Gap]}};
            ({{Kind, Length}}) -> #{{Kind => Length}};
            (bold) -> bold;
            (scroll) -> scroll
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

/// Check the values, including those for a dark theme, before using any of them.
fn validate(design: &Design, limits: &DesignLimits, rows: &[Vec<Style>]) -> Result<Vec<Pair>, Diagnostic> {
    if design.names.len() != rows.len() {
        return Err(Diagnostic::project("H015", "The Kit did not read a row for every Look. Report this with the project."));
    }
    let mut pairs = Vec::new();
    for (look, row) in design.names.iter().zip(rows) {
        let fail = |why: String| Diagnostic::project("H015", format!("{} · {look} · {why}", design.function));
        let length = |field: &str, value, min, max| {
            if (min..=max).contains(&value) { return Ok(()) }
            Err(fail(format!("Give {field} a length from {min} to {max} rem.")))
        };
        let pair = |dark, fill: &str, text: &str| {
            let side = if dark { "dark " } else { "" };
            let light = |field, color: &str| luminance(color).ok_or_else(|| {
                fail(format!("Write the {side}{field} as # and six hexadecimal digits, as in \"#17324d\"."))
            });
            let (a, b) = (light("fill", fill)?, light("text", text)?);
            if fill.eq_ignore_ascii_case(text) {
                return Err(fail(format!("The {side}text and fill are both {fill} (contrast 1:1). Change the text or fill color.")));
            }
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            if !limits.allow(text, fill, ratio) {
                let repair = repair(text, fill, limits.contrast);
                return Err(fail(format!("The {side}text {text} on {fill} has a contrast of {}:1, and a text needs {}:1. {repair}", cut(ratio), limits.contrast)));
            }
            Ok::<_, Diagnostic>(Pair { look: look.clone(), dark, fill: fill.to_owned(), text: text.to_owned(), ratio })
        };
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
                    let own = declarations(text).map_err(fail)?;
                    // The measured pair has to be the one that shows.
                    let paint = |name: &String| ["all", "color", "background", "background-color", "-webkit-text-fill-color"].iter().any(|own| name.eq_ignore_ascii_case(own));
                    if let Some((name, _)) = own.iter().find(|(name, _)| paint(name))
                        && row.iter().any(|choice| matches!(choice, Style::On(..)))
                    {
                        return Err(fail(format!("On gives this look its colors, and the Kit measures them. Take {name} out of Css, or take On out of the row.")));
                    }
                    "Css"
                }
            };
            if !seen.insert(field) {
                return Err(fail(format!("Keep only one {field} in this row.")));
            }
        }
    }
    Ok(pairs)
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
        for choice in row {
            if let Style::Css(text) = choice
                && let Some((_, why)) = files.refused(SHEET, text)
            {
                return Err(Diagnostic::project("H008", shown![Name(&design.function), " · ", Name(look), " · ", why]));
            }
            own.extend(choice.own().into_iter().map(|(name, value)| (look.clone(), name, value)));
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

/// Keep all declarations scoped to their look. Only an explicit second pair needs a media query.
fn sheet(design: &Design, rows: &[Vec<Style>]) -> String {
    use std::fmt::Write;
    let (mut text, mut dark) = (String::new(), String::new());
    for (name, row) in design.names.iter().zip(rows) {
        if row.is_empty() {
            continue;
        }
        let selector = format!(".aiv-look-{}", super::word(name));
        // Let Bold and the site's own rules take precedence over the inherited font.
        writeln!(text, ":where(button, input, select, textarea):where({selector}) {{ font: inherit; }}").unwrap();
        // Override the browser's link colors without outranking a link's own look or the site's CSS.
        if row.iter().any(|choice| matches!(choice, Style::On(..))) {
            writeln!(text, ":where({selector} a) {{ color: inherit; }}").unwrap();
        }
        write!(text, "{selector} {{").unwrap();
        for choice in row {
            match choice {
                Style::On(fill, ink, night) => {
                    write!(text, " background-color: {fill}; color: {ink};").unwrap();
                    if let Some((fill, ink)) = night {
                        writeln!(dark, "  {selector} {{ background-color: {fill}; color: {ink}; }}").unwrap();
                    }
                }
                Style::Bold => text.push_str(" font-weight: bold;"),
                Style::Scroll => text.push_str(" box-sizing: border-box; min-width: 0; max-width: 100%; overflow-x: auto;"),
                Style::Padding(n) => write!(text, " padding: {n}rem;").unwrap(),
                Style::Round(n) => write!(text, " border-radius: {n}rem;").unwrap(),
                Style::Row(gap) => write!(text, " display: flex; flex-wrap: wrap; gap: {gap}rem;").unwrap(),
                Style::Grid(least, gap) => write!(text, " display: grid; grid-template-columns: repeat(auto-fit, minmax(min({least}rem, 100%), 1fr)); gap: {gap}rem;").unwrap(),
                Style::Css(_) => {}
            }
        }
        // What the author writes wins over what the Kit does, wherever it stands in the row.
        for (name, value) in row.iter().flat_map(Style::own) {
            write!(text, " {name}: {value};").unwrap();
        }
        text.push_str(" }\n");
    }
    if !dark.is_empty() {
        writeln!(text, "@media (prefers-color-scheme: dark) {{\n{dark}}}").unwrap();
    }
    text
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
