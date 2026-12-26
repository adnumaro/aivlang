//! Compile the optional infra/ directory. The checked declarations are data,
//! never executable fragments supplied by the author.
mod documents;
mod entities;
mod http;
mod maps;
mod reads;
mod refresh;
mod storage;

use aiv_transition::show::{Message, Name};
use aiv_transition::shown;
use crate::{
    Diagnostic,
    contract::Contracts,
    project::{Checked, Entry},
};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default)]
pub(super) struct Storage {
    pub ddl: String,
    pub order: Vec<String>,
    pub draft: Option<(String, String)>,
    pub columns: BTreeMap<String, BTreeMap<String, String>>,
    pub primary: BTreeMap<String, String>,
    pub unique: std::collections::BTreeSet<(String, String)>,
    pub references: BTreeMap<(String, String), (String, String)>,
}

pub(super) fn identifier(name: &str) -> bool {
    name.len() <= 63
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

pub type Inputs = BTreeMap<String, String>;
pub fn inputs(root: &Path) -> Result<Inputs, Diagnostic> {
    let dir = root.join("infra");
    let mut result = BTreeMap::new();
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(Diagnostic::project(
            "I000",
            "Expected a regular infra/ directory.",
        ));
    }
    if !dir.try_exists()? {
        return Ok(result);
    }
    for child in fs::read_dir(dir)? {
        let entry = child?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".DS_Store" && entry.file_type()?.is_file() {
            continue;
        }
        if !entry.file_type()?.is_file()
            || !matches!(
                name.as_str(),
                "storage.toml"
                    | "entities.aivl"
                    | "reads.toml"
                    | "maps.toml"
                    | "http.toml"
                    | "documents.toml"
                    | "refresh.toml"
            )
        {
            return Err(Diagnostic::project(
                "I000",
                format!("Unknown contract or symbolic link · infra/{name}"),
            ));
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|e| Diagnostic::project("I000", format!("infra/{name} · {e}")))?;
        result.insert(name, text);
    }
    Ok(result)
}

/// A digest of each contract, for an approval of the whole program.
pub fn files(inputs: &Inputs) -> BTreeMap<String, String> {
    let digest = |(name, text): (&String, &String)| (format!("infra/{name}"), hash(text));
    inputs.iter().map(digest).collect()
}

#[derive(Default)]
pub struct Bundle {
    standalone: bool,
    entities: Option<serde_json::Value>,
    pub files: BTreeMap<String, String>,
    pub contracts: BTreeMap<String, String>,
    pub tables: BTreeMap<String, BTreeMap<String, String>>,
}

fn hash(source: &str) -> String {
    use std::fmt::Write;
    let mut value = String::with_capacity(64);
    for byte in Sha256::digest(source.as_bytes()) {
        write!(&mut value, "{byte:02x}").unwrap();
    }
    value
}

pub fn compile(
    inputs: &Inputs,
    app: &Checked,
    contracts: &Contracts,
) -> Result<Bundle, Diagnostic> {
    let mut bundle = Bundle::default();
    if inputs.is_empty() {
        if matches!(app.storage, Some(crate::database::Storage::Visible(_))) {
            return Err(Diagnostic::project(
                "P401",
                "Visibility declarations require a storage contract.",
            ));
        }
        return Ok(bundle);
    }
    if app.web.is_some() {
        return Err(Diagnostic::project(
            "H001",
            "Keep guarded web routes separate from other infrastructure plans.",
        ));
    }
    if app.mode == Entry::Private {
        return Err(Diagnostic::project(
            "P410",
            "Keep protected operations isolated from SQL projections and alternate endpoints.",
        ));
    }
    let fail = |code: &str, file: &str, error: String| {
        Diagnostic::project(code, Message::framed(shown!["infra/", Name(file), ".toml · "], &error))
    };
    let mut storage = if let Some(text) = inputs.get("entities.aivl") {
        // The entity contract is a complete visibility declaration, covered by
        // both the project ticket and generated bundle. Never combine policies.
        if inputs.len() != 1
            || app.storage.is_some()
            || app.mode == Entry::Transaction
            || app.manifest_hash.is_empty()
        {
            return Err(Diagnostic::project(
                "I007",
                "Use infra/entities.aivl alone for a SQL projection. Do not mix it with transaction storage, old plans or a second visibility declaration.",
            ));
        }
        let (model, report) = entities::compile(text)
            .map_err(|why| {
                Diagnostic::project("I007", Message::framed("infra/entities.aivl · ".into(), &why))
            })?;
        bundle.files.insert(
            "entities.json".into(),
            format!("{}\n", serde_json::to_string_pretty(&report).unwrap()),
        );
        bundle.entities = Some(report);
        model
    } else if let Some(text) = inputs.get("storage.toml") {
        storage::compile(text).map_err(|e| fail("I001", "storage", e))?
    } else {
        Storage::default()
    };
    if !storage.columns.is_empty() {
        bundle
            .files
            .insert("schema.sql".into(), storage.ddl.clone());
        bundle.files.insert(
            "storage.json".into(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&storage.order).unwrap()
            ),
        );
    }
    if let Some(text) = inputs.get("documents.toml") {
        let source =
            documents::compile(text, &mut storage).map_err(|e| fail("I005", "documents", e))?;
        bundle.files.insert("documents.json".into(), source);
    }
    for (name, code, emit) in [
        (
            "reads",
            "I002",
            reads::compile as fn(&str, &Storage) -> Result<String, String>,
        ),
        ("maps", "I003", maps::compile),
        ("refresh", "I006", refresh::compile),
    ] {
        if let Some(text) = inputs.get(&format!("{name}.toml")) {
            if storage.columns.is_empty() {
                return Err(fail(
                    code,
                    name,
                    "Declare the referenced tables in infra/storage.toml.".into(),
                ));
            }
            let source = emit(text, &storage).map_err(|e| fail(code, name, e))?;
            bundle.files.insert(format!("{name}.json"), source);
        }
    }
    if let Some(text) = inputs.get("http.toml") {
        if app.mode != Entry::Worker {
            return Err(fail(
                "I004",
                "http",
                "A read listener requires a pure JSON worker entry.".into(),
            ));
        }
        let (source, standalone) = http::compile(text, &app.entry, inputs.get("reads.toml"))
            .map_err(|e| fail("I004", "http", e))?;
        bundle.standalone = standalone;
        bundle.files.insert("routes.json".into(), source);
    }
    // Predicates, joins and ordering on opaque ciphertext are unsupported.
    // Every exception must name the precise public columns in this snapshot.
    match (&app.storage, storage.columns.is_empty()) {
        (None, false) if bundle.entities.is_some() => {}
        (Some(crate::database::Storage::Visible(visible)), false) => {
            if visible.len() != storage.columns.len()
                || storage.columns.iter().any(|(table, columns)| {
                    let Some(fields) = visible.get(table) else {
                        return true;
                    };
                    let mut expected = fields.split_ascii_whitespace().collect::<Vec<_>>();
                    expected.sort_unstable();
                    !expected.into_iter().eq(columns.keys().map(String::as_str))
                })
            {
                return Err(Diagnostic::project(
                    "P401",
                    "SQL visibility differs from the declared storage columns. Name every column of the table, as aivk form visible/TABLE columns=id,title.",
                ));
            }
        }
        (Some(crate::database::Storage::Visible(_)), true) => {
            return Err(Diagnostic::project(
                "P401",
                "Visibility declarations require a storage contract.",
            ));
        }
        (_, false) => {
            return Err(Diagnostic::project(
                "P401",
                "SQL projections require a form for each table, as aivk form visible/TABLE columns=id,title. Use an encrypted transaction for private data.",
            ));
        }
        (_, true) => {}
    }
    bundle.tables = storage.columns;
    bundle.contracts = inputs.iter().map(|(k, v)| (k.clone(), hash(v))).collect();

    let outputs = bundle
        .files
        .iter()
        .map(|(k, v)| (k, hash(v)))
        .collect::<BTreeMap<_, _>>();
    let manifest = serde_json::json!({"generator":"aivk","version":env!("CARGO_PKG_VERSION"),
        "contracts":bundle.contracts, "outputs":outputs,
        "project":hash(contracts.manifest()),"visible":contracts.visible()});
    bundle.files.insert(
        "manifest.json".into(),
        format!("{}\n", serde_json::to_string_pretty(&manifest).unwrap()),
    );
    Ok(bundle)
}

impl Bundle {
    #[cfg(feature = "server")]
    pub fn serve(
        &self,
        root: &Path,
        app: &Checked,
        port: u16,
        workers: u8,
    ) -> Result<(), Diagnostic> {
        if !self.standalone {
            return Err(Diagnostic::project(
                "I004",
                "serve requires [public] reads in infra/http.toml.",
            ));
        }
        let worker = self.build(root, app)?;
        aivlang::Plans::load(root)
            .and_then(|plans| plans.serve(&worker, port, workers))
            .map_err(|error| Diagnostic::project("B003", error.to_string()))
    }

    pub fn report(&self) -> serde_json::Value {
        let mut report = serde_json::json!({"contracts":self.contracts.keys().collect::<Vec<_>>(),
                           "tables":self.tables,"outputs":self.files.keys().collect::<Vec<_>>()});
        if let Some(entities) = &self.entities {
            report["entities"] = entities.clone();
        }
        report
    }
    /// Build in a private directory so a refused bundle cannot replace a live worker.
    pub fn build(&self, root: &Path, app: &Checked) -> Result<std::path::PathBuf, Diagnostic> {
        let out = root.join("build");
        if self.files.is_empty() && !out.join("aiv_infra").try_exists()? {
            return crate::runtime::build(root, app);
        }
        if out.is_symlink() {
            return Err(Diagnostic::project(
                "B003",
                "Generated output cannot be a symbolic link.",
            ));
        }
        fs::create_dir_all(&out)?;
        let stage = tempfile::tempdir_in(&out)?;
        let worker = crate::runtime::build(stage.path(), app)?;
        let target = out.join(worker.file_name().unwrap());
        self.install(root, Some((&worker, &target)))?;
        Ok(target)
    }

    pub fn publish(&self, root: &Path) -> Result<(), Diagnostic> {
        self.install(root, None)
    }

    fn install(&self, root: &Path, worker: Option<(&Path, &Path)>) -> Result<(), Diagnostic> {
        let out = root.join("build");
        let dest = out.join("aiv_infra");
        if out.is_symlink() || dest.is_symlink() {
            return Err(Diagnostic::project(
                "B003",
                "Generated output cannot be a symbolic link.",
            ));
        }
        fs::create_dir_all(&out)?;
        let stage = tempfile::tempdir_in(&out)?;
        let next = stage.path().join("next");
        let previous = stage.path().join("previous");
        fs::create_dir(&next)?;
        for (name, text) in &self.files {
            fs::write(next.join(name), text)?;
        }
        crate::terms::directory(&next, "build/aiv_infra")?;
        let replace = dest.try_exists()?;
        if replace {
            check_owned(&dest)?;
            fs::rename(&dest, &previous)?;
        }
        let emit = !self.files.is_empty();
        let mut installed = false;
        let result = (|| -> std::io::Result<()> {
            if emit {
                fs::rename(&next, &dest)?;
                installed = true;
            }
            if let Some((source, target)) = worker {
                fs::rename(source, target)?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            if (installed && fs::rename(&dest, &next).is_err())
                || (replace && fs::rename(&previous, &dest).is_err())
            {
                let saved = stage.keep();
                return Err(Diagnostic::project(
                    "B003",
                    format!("Recover previous bundle in {}", saved.display()),
                ));
            }
            return Err(error.into());
        }
        Ok(())
    }
}

fn check_owned(dest: &Path) -> Result<(), Diagnostic> {
    let unmanaged = || {
        Diagnostic::project(
            "B003",
            "Refusing to overwrite an unmanaged build/aiv_infra.",
        )
    };
    let marker = dest.join("manifest.json");
    if marker.is_symlink() || !marker.is_file() {
        return Err(unmanaged());
    }
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(marker)?).map_err(|_| unmanaged())?;
    if report["generator"] != "aivk" {
        return Err(unmanaged());
    }
    let files = report["outputs"].as_object().ok_or_else(unmanaged)?;
    for item in fs::read_dir(dest)? {
        let item = item?;
        let name = item.file_name().into_string().map_err(|_| unmanaged())?;
        if !item.file_type()?.is_file() || (name != "manifest.json" && !files.contains_key(&name)) {
            return Err(unmanaged());
        }
    }
    Ok(())
}
