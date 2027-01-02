//! A stylesheet on a page with a local form cannot wait for an answer before it asks for
//! an image or a font. Put those files in the rules and keep imports as stylesheets.
use super::{DIR, Files, Kind, Sheet, base64, decoded, encoded, media, quote};
use crate::Diagnostic;
use aiv_transition::shown;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
};

const PREFIX: &str = "aiv-local-";

#[derive(Clone, Default, PartialEq)]
pub(super) struct Sheets {
    copies: BTreeMap<String, String>,
    pub(super) originals: BTreeMap<String, String>,
    imports: BTreeMap<String, BTreeSet<String>>,
}

impl Sheets {
    pub(super) fn is_copy(&self, name: &str) -> bool {
        self.originals.contains_key(name)
    }
}

/// One place to fill in the original text. Two places can name the same file.
struct Place {
    range: Range<usize>,
    file: String,
    fragment: String,
    import: bool,
}

#[derive(Default)]
struct Plan {
    places: BTreeMap<String, Vec<Place>>,
    data: BTreeMap<String, String>,
    /// Imports before the sheets that load them, except for a return to a sheet still open.
    order: Vec<String>,
    /// Which sheets need a copy if this one changes.
    parents: BTreeMap<String, Vec<String>>,
    changed: BTreeSet<String>,
}

impl Plan {
    fn read(&mut self, files: &Files, name: &str) -> Result<BTreeSet<String>, Diagnostic> {
        let Some(text) = files.styles.get(name) else {
            let why = shown![
                quote(&format!("{DIR}/{name}")),
                " is no stylesheet. Write the address of a CSS file."
            ];
            return Err(Diagnostic::project("H008", why));
        };
        let mut imports = BTreeSet::new();
        let mut places = Vec::new();
        for address in Sheet::read(text).addresses {
            let (own, file) = address.target(files, name, true)?;
            if address.kind == Kind::Late {
                continue;
            }
            let import = address.kind == Kind::Import;
            if import {
                if !files.styles.contains_key(&file) {
                    let why = shown![quote(own), " is no stylesheet. Import a CSS file."];
                    return Err(address.refuse(files, name, why));
                }
                if imports.insert(file.clone()) {
                    self.parents
                        .entry(file.clone())
                        .or_default()
                        .push(name.to_owned());
                }
            } else {
                self.changed.insert(name.to_owned());
                if !self.data.contains_key(&file) {
                    let bytes = match files.generated(&file) {
                        Some(bytes) => base64(bytes),
                        None => base64(&fs::read(files.dir.join(&file))?),
                    };
                    let data = format!("data:{};base64,{bytes}", media(&file).replace(' ', ""));
                    self.data.insert(file.clone(), data);
                }
            }
            // Keep a view of a picture, without putting a quote or a closing parenthesis
            // from the decoded address back into the CSS.
            let fragment = own.split_once('#').map_or_else(String::new, |(_, id)| {
                format!("#{}", encoded(decoded(id).as_deref().unwrap_or(id)))
            });
            places.push(Place {
                range: address.range,
                file,
                fragment,
                import,
            });
        }
        self.places.insert(name.to_owned(), places);
        Ok(imports)
    }

    /// The readers of a changed sheet also need a copy. Walk back along the imports, so
    /// that an import cycle changes as a whole even if just one sheet names an image.
    fn copies(&mut self, files: &Files) -> BTreeMap<String, String> {
        let mut open: Vec<_> = self.changed.iter().cloned().collect();
        while let Some(name) = open.pop() {
            for parent in self.parents.remove(&name).unwrap_or_default() {
                if self.changed.insert(parent.clone()) {
                    open.push(parent);
                }
            }
        }
        // A cycle cannot put the digest of each sheet in the other one. Give the files
        // names that change with their inputs, before writing any of the addresses.
        let mut sum = Sha256::new();
        for (name, text) in self
            .places
            .keys()
            .map(|name| (name, &files.styles[name]))
            .chain(&self.data)
        {
            for part in [name, text] {
                sum.update((part.len() as u64).to_be_bytes());
                sum.update(part.as_bytes());
            }
        }
        let version = super::digest(&sum.finalize());
        self.changed
            .iter()
            .enumerate()
            .map(|(at, name)| (name.clone(), format!("{PREFIX}{version}-{at}.css")))
            .collect()
    }

    fn write(
        &self,
        files: &Files,
        name: &str,
        copies: &BTreeMap<String, String>,
    ) -> Result<String, Diagnostic> {
        let text = &files.styles[name];
        let mut out = String::new();
        let mut at = 0;
        for place in &self.places[name] {
            out.push_str(&text[at..place.range.start]);
            if place.import {
                let target = copies.get(&place.file).unwrap_or(&place.file);
                if files.styles.contains_key(target) {
                    out.push_str(&files.address(target, "")?);
                } else {
                    // The return edge of a cycle. Its name already has the digest above.
                    out.push('/');
                    out.push_str(target);
                }
            } else {
                out.push_str(&self.data[&place.file]);
            }
            out.push_str(&place.fragment);
            at = place.range.end;
        }
        out.push_str(&text[at..]);
        Ok(out)
    }
}

impl Files {
    /// Start with the sheets named by these pages. Other pages keep the original bytes.
    pub(crate) fn prepare_local(&mut self, names: &BTreeSet<String>) -> Result<(), Diagnostic> {
        for copy in std::mem::take(&mut self.local).originals.keys() {
            self.names.remove(copy);
            self.styles.remove(copy);
        }
        let mut plan = Plan::default();
        let mut open: Vec<_> = names.iter().map(|name| (name.clone(), false)).collect();
        while let Some((name, finish)) = open.pop() {
            if finish {
                plan.order.push(name);
            } else if !self.local.imports.contains_key(&name) {
                let imports = plan.read(self, &name)?;
                open.push((name.clone(), true));
                open.extend(imports.iter().map(|file| (file.clone(), false)));
                self.local.imports.insert(name, imports);
            }
        }
        let copies = plan.copies(self);
        for name in &plan.order {
            if let Some(copy) = copies.get(name) {
                self.written(copy, "local forms", plan.write(self, name, &copies)?)?;
                self.local.originals.insert(copy.clone(), name.clone());
            }
        }
        self.local.copies = copies;
        Ok(())
    }

    /// Names in static/, without the first slash. A sheet that needs no copy has no entry.
    pub(crate) fn local_sheets(&self) -> &BTreeMap<String, String> {
        &self.local.copies
    }

    /// Count a sheet just once, however many paths of imports reach it.
    pub(crate) fn local_bytes(&self, names: &BTreeSet<String>) -> usize {
        let mut seen = BTreeSet::new();
        let mut open: Vec<_> = names
            .iter()
            .map(|name| self.local.originals.get(name).unwrap_or(name))
            .collect();
        let mut bytes = 0;
        while let Some(name) = open.pop() {
            if seen.insert(name) {
                let file = self.local.copies.get(name).unwrap_or(name);
                bytes += self
                    .original_bytes
                    .get(file)
                    .copied()
                    .unwrap_or_else(|| self.styles.get(file).map_or(0, String::len));
                if let Some(imports) = self.local.imports.get(name) {
                    open.extend(imports);
                }
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::css::{Word, plain};

    fn site(inputs: &[(&str, &str)]) -> (tempfile::TempDir, Files) {
        let root = tempfile::tempdir().unwrap();
        for (name, text) in inputs {
            let path = root.path().join(DIR).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let files = Files::read(root.path()).unwrap();
        (root, files)
    }

    #[test]
    fn only_the_addresses_change_and_the_judge_still_knows_the_rules() {
        let main = r#"@\69mport url("nested/theme\2e CSS") layer(cards) supports(content: "wide") print;
@import 'look.css';
/* url(not-a-file) */
.label { content: "url(not-a-file)" }"#;
        let theme = r#"@font-face { src: local('Wide'), u\72l('../type.woff2?v=1') format('woff2') }
.card { background: image-set('../art/a%20b.png' type('image/png') 1x, URL( ../art/a\ b.png ) 2x);
        content: url("/flag.svg#view") }"#;
        let (root, mut files) = site(&[
            ("main.css", main),
            ("nested/theme.CSS", theme),
            ("type.woff2", "abc"),
            ("art/a b.png", "ab"),
            ("flag.svg", "a"),
            ("other.css", ".other { background: url(flag.svg) }"),
        ]);
        files
            .stylesheet(".aiv-look-red { color: red }".into())
            .unwrap();
        files.check(&[]).unwrap();
        let roots = BTreeSet::from(["main.css".into()]);
        let original = files.address("main.css", "").unwrap();
        files.prepare_local(&roots).unwrap();
        files.check(&[]).unwrap();
        assert_eq!(files.address("main.css", "").unwrap(), original);
        let copies = files.local_sheets();
        assert_eq!(copies.len(), 2);
        let front = &copies["main.css"];
        let inner = &copies["nested/theme.CSS"];
        assert!(files.names.contains(front) && files.names.contains(inner));
        let expected = main
            .replace(r"nested/theme\2e CSS", &files.address(inner, "").unwrap())
            .replace(
                "'look.css'",
                &format!("'{}'", files.address("look.css", "").unwrap()),
            );
        assert_eq!(files.styles[front], expected);
        let expected = theme
            .replace("../type.woff2?v=1", "data:font/woff2;base64,YWJj")
            .replace("../art/a%20b.png", "data:image/png;base64,YWI=")
            .replace(r"../art/a\ b.png", "data:image/png;base64,YWI=")
            .replace("/flag.svg", "data:image/svg+xml;base64,YQ==");
        let out = root.path().join("copy.css");
        files.copy(inner, &out).unwrap();
        assert_eq!(fs::read_to_string(&out).unwrap(), expected);
        files.copy("nested/theme.CSS", &out).unwrap();
        assert_eq!(fs::read_to_string(out).unwrap(), theme);
        let looks = files.looks();
        let address = files.address(front, "").unwrap();
        let loaded = BTreeSet::from([looks.named(&address).unwrap()]);
        assert!(looks.loads_dress(&loaded));
        assert!(looks.dress_files().any(|name| name == front));
        assert!(looks.missing(&Word::Class("card"), &loaded, true).is_none());
        let size =
            files.styles[front].len() + files.styles[inner].len() + files.styles["look.css"].len();
        assert_eq!(files.local_bytes(&roots), size);
        assert_eq!(
            files.local_bytes(&[front.clone(), inner.clone(), "main.css".into()].into()),
            size
        );
    }

    #[test]
    fn an_import_cycle_has_one_copy_per_changed_sheet_and_counts_each_one_once() {
        let (root, mut files) = site(&[
            (
                "a.css",
                "@import 'a.css'; @import 'b.css' print; @import 'b.css' screen;",
            ),
            (
                "b.css",
                "@import url(a.css); .tile { background: url(tile.png) }",
            ),
            ("tile.png", "abc"),
        ]);
        let roots = BTreeSet::from(["a.css".into()]);
        files.prepare_local(&roots).unwrap();
        let copies = files.local_sheets();
        assert_eq!(copies.len(), 2);
        let first = &copies["a.css"];
        let before = files.address(first, "").unwrap();
        let second = &copies["b.css"];
        let expected = files.styles[first].len() + files.styles[second].len();
        assert_eq!(files.local_bytes(&roots), expected);
        for (name, target) in [(first, vec![first, second, second]), (second, vec![first])] {
            let sheet = Sheet::read(&files.styles[name]);
            let found: Vec<_> = sheet
                .addresses
                .iter()
                .filter(|a| a.kind == Kind::Import)
                .map(|a| plain(a.found.as_ref().unwrap()).strip_prefix('/').unwrap())
                .collect();
            assert_eq!(
                found,
                target.into_iter().map(String::as_str).collect::<Vec<_>>()
            );
        }
        fs::write(root.path().join(DIR).join("tile.png"), "changed").unwrap();
        files.prepare_local(&roots).unwrap();
        let after = files.address(&files.local_sheets()["a.css"], "").unwrap();
        assert_ne!(before, after);
        assert_eq!(files.names.len(), 5);
    }

    #[test]
    fn a_sheet_without_any_files_to_embed_keeps_its_address() {
        let main = "@import 'look.css';\r\n";
        let (_root, mut files) = site(&[
            ("main.css", main),
            ("other.css", ".badge { mask: url(shape.svg#part) }"),
            ("shape.svg", "<svg/>"),
        ]);
        files
            .stylesheet(".aiv-look-red { color: red }".into())
            .unwrap();
        let before = files.names.clone();
        let roots = BTreeSet::from(["main.css".into()]);
        files.prepare_local(&roots).unwrap();
        assert_eq!(files.names, before);
        assert!(files.local_sheets().is_empty());
        assert_eq!(
            files.local_bytes(&roots),
            main.len() + files.styles["look.css"].len()
        );
    }

    #[test]
    fn a_fragment_in_a_shape_names_the_sheet_and_line_that_must_change() {
        for property in [
            "filter",
            "MASK",
            "clip-path",
            r"f\69lter",
            "-webkit-mask-image",
        ] {
            let text = format!(".icon {{\r\n {property}/**/: u\\72l('shape.svg?v=2\\23 part') }}");
            let (_root, mut files) = site(&[
                ("main.css", "@import 'theme.css';"),
                ("theme.css", &text),
                ("shape.svg", "<svg/>"),
            ]);
            files.check(&[]).unwrap();
            let error = files
                .prepare_local(&["main.css".into()].into())
                .unwrap_err();
            assert_eq!(error.code, "H008");
            assert!(
                error.message.contains("\"static/theme.css\" · line 2"),
                "{}",
                error.message
            );
            assert!(error.message.contains("inline drawing"));
        }
    }

    #[test]
    fn a_copy_never_replaces_a_file_or_folder_of_the_author() {
        let (root, mut files) = site(&[
            ("main.css", "main { background: url(a.png) }"),
            ("a.png", "a"),
        ]);
        let roots = BTreeSet::from(["main.css".into()]);
        files.prepare_local(&roots).unwrap();
        let copy = &files.local_sheets()["main.css"];
        let folder = root.path().join(DIR).join(copy.to_ascii_uppercase());
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("mine.txt"), "mine").unwrap();
        let mut next = Files::read(root.path()).unwrap();
        let error = next.prepare_local(&roots).unwrap_err();
        assert_eq!(error.code, "H008");
        assert!(error.message.contains("mine.txt"));
        assert!(!next.names.contains(copy));
    }

    #[test]
    fn a_missing_file_or_data_written_by_the_author_is_still_refused() {
        for address in ["no.png", "data:image/png;base64,YQ=="] {
            let css = format!("main {{\n background: url({address}) }}");
            let (_root, mut files) = site(&[("main.css", &css)]);
            let error = files
                .prepare_local(&["main.css".into()].into())
                .unwrap_err();
            assert_eq!(error.code, "H008");
            assert!(error.message.contains("\"static/main.css\" · line 2"));
            assert!(error.message.contains(address));
            assert!(files.check(&[]).is_err());
        }
    }
}
