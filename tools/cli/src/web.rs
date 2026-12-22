//! Guarded HTTP resources. Only the manifest can expose a named query.
//! A query receives a member projection and a separate, closed request.
mod openapi;
mod projection;
mod records;
mod related;
mod ui;
use aiv_transition::show::{Message};
use crate::{
    Diagnostic, backend, operation::InterfaceType as Ty, project::Checked, runtime, typed_vote,
};
use aiv_core::ast::TypedFunction;
use aiv_transition::{Web, valid_name};
pub(crate) use projection::project;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

const COLLECTION_DEFAULT: usize = 20;
const COLLECTION_MAX: usize = 100;
const ROOM_TTL_SECONDS: usize = 15;
const ROOM_MAX_PEERS: usize = 64;
const EDIT_WINDOW: usize = 16;
const DOCUMENT_MAX_TARGETS: usize = 64;
const DOCUMENT_MAX_USES: usize = 1024;

pub(crate) struct Service {
    pub records: Option<String>,
    pub record_sources: BTreeMap<String, String>,
    pub shards: Vec<String>,
    pub rebalance: bool,
    pub report: Value,
    spec: Value,
    #[cfg(feature = "server")]
    dispatch: String,
}

fn invalid(reason: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("H001", reason)
}

pub(crate) fn exported<'a>(
    app: &'a Checked,
    module: &str,
    name: &str,
) -> Option<&'a TypedFunction> {
    app.modules
        .get(module)?
        .definitions
        .functions
        .iter()
        .find(|f| f.publicity.is_public() && f.name.as_ref().is_some_and(|(_, n)| n == name))
}

// Only called on records already accepted by the wire shape checker.
pub(crate) fn fields(app: &Checked, record: &Ty) -> BTreeMap<String, Ty> {
    let Ty::Named(_, module, name, _) = record else {
        unreachable!()
    };
    let def = app.modules[module]
        .definitions
        .custom_types
        .iter()
        .find(|t| t.name == name.as_str())
        .unwrap();
    def.constructors[0]
        .arguments
        .iter()
        .map(|field| {
            (
                field.label.as_ref().unwrap().1.to_string(),
                Ty::of(&field.type_, &mut BTreeMap::new()),
            )
        })
        .collect()
}

/// Every stored value with the lowest role that reads it and its type. Named
/// queries only receive member fields, so these rows already bound them.
pub(crate) fn readers(app: &Checked) -> BTreeMap<String, (String, String)> {
    type Rows = BTreeMap<String, (String, String)>;
    // The variants of an enum are part of what it stores.
    fn spelled(app: &Checked, ty: &Ty) -> String {
        let Ty::Named(_, module, name, args) = ty else {
            unreachable!()
        };
        let Some(checked) = app.modules.get(module) else {
            let args: Vec<_> = args.iter().map(|item| spelled(app, item)).collect();
            return if args.is_empty() {
                name.clone()
            } else {
                format!("{name}({})", args.join(", "))
            };
        };
        let types = &checked.definitions.custom_types;
        let def = types.iter().find(|t| t.name == name.as_str()).unwrap();
        let variants: Vec<_> = def.constructors.iter().map(|c| c.name.as_str()).collect();
        format!("{module}.{name} {{ {} }}", variants.join(" "))
    }
    fn add(app: &Checked, path: String, ty: &Ty, role: &str, rows: &mut Rows) {
        let Ty::Named(_, module, _, args) = ty else {
            unreachable!()
        };
        if module == aiv_core::type_::PRELUDE_MODULE_NAME {
            for item in args {
                add(app, path.clone(), item, role, rows);
            }
        } else {
            for (field, ty) in fields(app, ty) {
                add(app, format!("{path}.{field}"), &ty, role, rows);
            }
        }
        rows.insert(path, (role.to_string(), spelled(app, ty)));
    }
    let mut rows = BTreeMap::new();
    let Some(gate) = &app.gate else {
        return rows;
    };
    let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
    let entry = exported(app, &app.entry, "main").unwrap();
    let state = ty(&entry.arguments[usize::from(!gate.unary)].type_);
    let roles = &gate.report()["read"];
    for (field, ty) in fields(app, &state) {
        let role = roles[&field].as_str().unwrap();
        add(app, field, &ty, role, &mut rows);
    }
    for (family, report) in record_families(app) {
        let create = report["operations"]["create"]["operation"]
            .as_str()
            .unwrap();
        let (module, name) = create.split_once('.').unwrap();
        let output = ty(&exported(app, module, name).unwrap().return_type);
        let [item, _] = related::builtin(&output, "Result").unwrap() else {
            unreachable!()
        };
        let role = report["read"].as_str().unwrap();
        for (field, ty) in fields(app, item) {
            add(app, format!("{family}[].{field}"), &ty, role, &mut rows);
        }
    }
    rows
}

pub(crate) fn record_families(app: &Checked) -> impl Iterator<Item = (&String, &Value)> {
    app.web
        .iter()
        .filter_map(|web| web.report["records"].as_object())
        .flatten()
}

fn segment(s: &str) -> bool {
    valid_name(s) && !s.contains('/') && s.len() <= 64
}

// Resolve the exact operation before interpolating its BEAM name into dispatch.
fn operation_target<'a>(app: &'a Checked, operation: &str) -> Option<(&'a TypedFunction, String)> {
    let (module, function) = operation.split_once('.')?;
    if !valid_name(module)
        || !valid_name(function)
        || function.contains('/')
        || !app.effects.get(operation).is_some_and(|row| row.is_empty())
    {
        return None;
    }
    let handler = exported(app, module, function)?;
    let target = aiv_core::erlang::escape_erlang_existing_name(function);
    Some((
        handler,
        format!("'{}':'{target}'", backend::beam_name(module)),
    ))
}

fn binary_fields(fields: &BTreeMap<String, Ty>) -> String {
    fields
        .keys()
        .map(|field| format!("<<\"{field}\">>"))
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn check(
    app: &mut Checked,
    mut config: Web,
    rule: Option<String>,
) -> Result<Service, Diagnostic> {
    let Some(gate) = &app.gate else {
        return Err(invalid(
            "Web routes require edition 3, 4 or 5, a typed transaction and [access].",
        ));
    };
    let base = &config.base;
    if !base.strip_prefix('/').is_some_and(segment) || config.post.len() > 32 {
        return Err(invalid(
            "Use one /resource base and at most 32 named POST queries.",
        ));
    }
    if config.owned.is_some() && (gate.policy.publish.is_some() || !gate.exposed.is_empty()) {
        return Err(invalid(
            "Private web.owned collections cannot use publication approvals or plaintext SQL fields (Exp). Use a separate service for those records.",
        ));
    }
    let entry = exported(app, &app.entry, "main").unwrap();
    let state = Ty::of(
        &entry.arguments[usize::from(!gate.unary)].type_,
        &mut BTreeMap::new(),
    );
    typed_vote::web_record(&state, &app.modules)?;
    let state_fields = fields(app, &state);
    let related = related::check(app, &state_fields, &config)?;
    // Use the verified layout everywhere, including inferred parent fields.
    if let Some(layout) = &related {
        for (name, field) in layout.documents.values().flatten() {
            if !field.is_empty() {
                config.collections.get_mut(name).unwrap().within = Some(field.clone());
            }
        }
    }
    let visible: BTreeMap<_, _> = state_fields
        .into_iter()
        .filter(|(k, _)| gate.can_read("member", k))
        .collect();
    let published = gate.policy.publish.is_some();
    let mut spec = openapi::resource(app, &state, &config);
    let mut routes = BTreeMap::new();
    let mut names = String::new();
    let mut calls = String::new();
    let mut selectors = String::new();
    for (name, operation) in &config.post {
        if !segment(name) || name == "publish" {
            return Err(invalid(
                "Use a lowercase route name of up to 64 characters. Reserve publish for the approved publication policy.",
            ));
        }
        let missing = || {
            invalid(format!(
                "Route {name} requires an exported pure operation (view, request) -> response or Result(response, reason). Use public records."
            ))
        };
        let (handler, target) = operation_target(app, operation).ok_or_else(missing)?;
        let [view, body] = handler.arguments.as_slice() else {
            return Err(missing());
        };
        let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
        let view = ty(&view.type_);
        let body = ty(&body.type_);
        let output = ty(&handler.return_type);
        let (answer, rejected) = match &output {
            Ty::Named(_, m, t, parts)
                if m == aiv_core::type_::PRELUDE_MODULE_NAME && t == "Result" =>
            {
                (&parts[0], Some(&parts[1]))
            }
            _ => (&output, None),
        };
        let wire = |t| typed_vote::web_record(t, &app.modules);
        let (projection, request, response) = (wire(&view)?, wire(&body)?, wire(answer)?);
        let callee = format!("{target}(View, Body)");
        let result = if let Some(reason) = rejected {
            let failure = wire(reason)?;
            format!(
                "case {callee} of\n        {{ok,V}} -> web_encode({response},V);\n        {{error,E}} -> {{rejected,web_encode({failure},E)}}\n    end"
            )
        } else {
            format!("web_encode({response}, {callee})")
        };
        let selected = fields(app, &view);
        if let Some(approved) = config.projections.get(name)
            && (selected.len() != approved.len()
                || approved.iter().any(|field| !selected.contains_key(field)))
        {
            return Err(Diagnostic::project(
                "H005",
                format!("Route {name} must match the exact field set in web.queries.{name}."),
            ));
        }
        for (field, t) in &selected {
            if visible.get(field) != Some(t) {
                return Err(Diagnostic::project(
                    "H002",
                    format!(
                        "Route {name} cannot select {field}. Use a member field with the same nominal type as the stored record."
                    ),
                ));
            }
        }
        let path = format!("{base}/{{key}}/{name}");
        let mut post = openapi::query(app, &body, answer, rejected, config.owned);
        post["x-aiv-operation"] = json!(operation);
        spec["paths"][&path] = json!({"post":post});
        routes.insert(
            name,
            json!({"operation":operation,"read":selected.keys().collect::<Vec<_>>()}),
        );
        writeln!(names, "web_query_name(<<\"{name}\">>) -> true;").unwrap();
        let keys = binary_fields(&selected);
        writeln!(selectors, "web_query_fields(<<\"{name}\">>) -> [{keys}];").unwrap();
        writeln!(calls, "web_query(<<\"{name}\">>, Value, Request) ->\n    View = web_project({projection}, Value),\n    Body = decode_record({request}, Request),\n    {result};").unwrap();
    }
    // A changed HTTP authority surface needs a new directory activation.
    // Keep storage and the grant identity of non-web projects unchanged.
    let mut dispatch = format!(
        "web_base() -> <<\"{base}\">>.\n{names}web_query_name(_) -> false.\n{calls}web_query(_,_,_) -> throw(bad_record).\n"
    );
    let mut authority = format!("aiv/web v1\n{}\n{dispatch}", gate.digest);
    let mut report = json!({"base":base,"transport":"loopback","authentication":"bearer",
        "get":"filtered","put":"owner","publish":published,"queries":routes});
    if let Some(ui) = &config.ui {
        let page = ui::check(app, &visible, base, ui)?;
        report["transport"] = json!("https");
        authority.push_str(&page.authority);
        dispatch.push_str(&page.dispatch);
        // Keep browser routes outside the JSON API's global bearer scheme.
        spec["x-aiv-ui"] = page.report.clone();
        report["ui"] = page.report;
    }
    if !config.shards.is_empty() {
        let binding = format!(
            "aiv/shards/v1\n{}\n",
            config.shards.iter().cloned().collect::<Vec<_>>().join(",")
        );
        authority.push_str(&binding);
        report["distribution"] =
            json!({"algorithm":"aiv/shards/v1","unit":"project","primaries":config.shards});
        if config.rebalance {
            authority.push_str("aiv/rebalance/v1\n");
            report["distribution"]["rebalance"] = json!("aiv/rebalance/v1");
        }
    }
    let collection = format!(
        "web_collection() -> {}.\nweb_collection_default() -> {COLLECTION_DEFAULT}.\nweb_collection_max() -> {COLLECTION_MAX}.\n",
        config.collection
    );
    // Keep existing directory grants valid when the base has no GET route.
    if config.collection {
        authority.push_str(&collection);
        report["collection"] = json!({"method":"GET","path":base,"read":["key","version"],
            "default_limit":COLLECTION_DEFAULT,"max_limit":COLLECTION_MAX});
    }
    dispatch.push_str(&collection);
    let owned = format!("web_owned() -> {}.\n", config.owned.unwrap_or_default());
    if let Some(quota) = config.owned {
        authority.push_str(&owned);
        report["get"] = json!("owner");
        report["put"] = json!("owner_update");
        report["owned"] = json!({"method":"POST","path":base,"quota":quota,
            "key":"host","request_ids":"per_owner"});
    }
    dispatch.push_str(&owned);
    let collections = related::dispatch(&config);
    if related.is_some() {
        authority.push_str(&collections);
        report["collections"] = json!(config.collections);
    }
    dispatch.push_str(&collections);
    if let Some(related) = &related
        && !related.documents.is_empty()
    {
        let documents = related::document_dispatch(&related.documents);
        authority.push_str(&documents);
        dispatch.push_str(&documents);
        report["put"] = json!("owner_create");
        report["documents"] = json!({"roots":config.documents,"fields":related.documents});
    } else {
        dispatch.push_str("web_documents() -> #{}.\n");
    }
    writeln!(
        dispatch,
        "web_doc_targets() -> {DOCUMENT_MAX_TARGETS}.\nweb_doc_uses() -> {DOCUMENT_MAX_USES}."
    )
    .unwrap();
    let entries = config
        .collaborate
        .iter()
        .map(|name| format!("<<\"{name}\">> => true"))
        .collect::<Vec<_>>()
        .join(",");
    let rooms = format!("web_rooms() -> #{{{entries}}}.\n");
    if !config.collaborate.is_empty() {
        report["collaborate"] = json!({
            "rooms":config.collaborate, "ttl_seconds":ROOM_TTL_SECONDS,
            "max_peers":ROOM_MAX_PEERS, "edit_window":EDIT_WINDOW
        });
        // Rooms and edits affect grants. The persisted record is unchanged.
        authority.push_str(&rooms);
        writeln!(authority, "{}", report["collaborate"]).unwrap();
    }
    dispatch.push_str(&rooms);
    writeln!(
        dispatch,
        "web_edit_window() -> {EDIT_WINDOW}.\nweb_peer_limit() -> {ROOM_MAX_PEERS}.\nweb_lease_us() -> {ROOM_TTL_SECONDS} * 1000000."
    )
    .unwrap();
    // The checked projection in web_query already binds every field. Copy
    // only those fields into the worker without changing the grant identity.
    dispatch.push_str(&selectors);
    dispatch.push_str("web_query_fields(_) -> throw(bad_record).\n");
    // Select implementations from the checked contract, independently of
    // the existing grant fingerprint. Unselected routes fail closed.
    if related.is_some() {
        dispatch.push_str("-define(AIV_RELATED, true).\n");
    }
    if !config.documents.is_empty() {
        dispatch.push_str("-define(AIV_DOCUMENTS, true).\n");
    }
    if !config.collaborate.is_empty() {
        dispatch.push_str("-define(AIV_ROOMS, true).\n");
    }
    let mut record_sources = BTreeMap::new();
    let records = if let Some(mut rule) = rule {
        // Bind a behavior change only when the emitter actually used it.
        // Package these same modules so the policy and the worker agree.
        let mut guard_alias_utf8 = false;
        for (name, module) in &app.modules {
            let (source, features) = backend::generate_with_features(module);
            record_sources.insert(name.clone(), source);
            guard_alias_utf8 |= features.guard_alias_utf8;
        }
        if guard_alias_utf8 {
            rule = runtime::shape_id(&format!("aiv/records/guard-alias-utf8/v1 {rule}"));
            report["rule_features"] = json!(["guard_alias_utf8"]);
        }
        let family = records::check(app, &config, &state, &rule, &mut spec)?;
        authority.push_str(&family.dispatch);
        dispatch.push_str(&family.dispatch);
        report["records"] = family.report;
        Some(family.shape)
    } else {
        None
    };
    let gate = app.gate.as_mut().unwrap();
    gate.digest = runtime::shape_id(&authority);
    gate.owned = config.owned;
    gate.documents = !config.documents.is_empty();
    gate.related = related.map(|layout| layout.shape);
    Ok(Service {
        records,
        record_sources,
        rebalance: config.rebalance,
        shards: config.shards.into_iter().collect(),
        report,
        spec,
        #[cfg(feature = "server")]
        dispatch,
    })
}

pub(crate) fn document(app: &Checked) -> Result<&Value, Diagnostic> {
    app.web
        .as_ref()
        .map(|service| &service.spec)
        .ok_or_else(|| invalid("No [web] resource in this project."))
}

#[cfg(feature = "server")]
impl Service {
    pub fn host(&self) -> String {
        format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}",
            self.dispatch,
            aiv_http::WEB_CODEC,
            aiv_http::WEB,
            aiv_server::OWNED,
            aiv_server::RELATED,
            aiv_server::COLLABORATION,
            aiv_server::DOCUMENTS
        )
    }
}

#[cfg(feature = "server")]
#[test]
fn regrouping_preserves_the_compiled_gate_and_worker_selectors() {
    use crate::project;
    for (name, members) in [
        ("tasks", "['effort','status','title']"),
        (
            "shipments",
            "['reference','origin','destination','weight','size','fragile','priority','events','delivery']",
        ),
        (
            "narrative",
            "['title','sheets','flows','nodes','connections','scenes','layers','pins']",
        ),
        (
            "documents",
            "['title','sheets','flows','nodes','connections','scenes','layers','pins']",
        ),
    ] {
        let root = std::path::Path::new("../../examples").join(name);
        let flat = project::config(&root).unwrap();
        let mut grouped: toml::Table = flat.parse().unwrap();
        grouped["access"] = format!("owner=['notes']\nmember={members}")
            .parse::<toml::Table>()
            .unwrap()
            .into();
        let compile =
            |config| project::check_config(config, &mut project::load(&root).unwrap(), &Default::default()).unwrap();
        let old = compile(&flat);
        let new = compile(&grouped.to_string());
        assert_ne!(old.manifest_hash, new.manifest_hash);
        let (a, b) = (old.gate.unwrap(), new.gate.unwrap());
        assert_eq!(a.policy.read, b.policy.read, "{name}");
        assert_eq!(a.host(), b.host(), "{name}");
        assert_eq!(a.exposed, b.exposed, "{name}");
        assert!(old.web.unwrap().host() == new.web.unwrap().host(), "{name}");
    }
}

#[cfg(feature = "server")]
#[test]
fn worker_selection_matches_the_checked_projection_without_changing_grants() {
    let root = std::path::Path::new("../../examples/tasks");
    let mut sources = crate::project::load(root).unwrap();
    let app = crate::project::check(root, &mut sources).unwrap();
    // The dev.21 service allowed owners to read notes and members to read
    // title. Neither field belongs in the estimate worker.
    assert_eq!(
        app.gate.unwrap().digest,
        "bda139ec3b344c5d5737194ad39def67a03ebdb0224a731b1480c40904b1316b"
    );
    let host = app.web.unwrap().host();
    assert!(host.contains(r#"web_query_fields(<<"estimate">>) -> [<<"effort">>,<<"status">>];"#));
    assert!(
        host.contains(
            "web_evaluate(Name, Key, V, maps:with(web_query_fields(Name), Value), Request)"
        )
    );
}
