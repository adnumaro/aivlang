//! A browser page can see and return only the same member projection.
//! The host owns authentication, form control fields and the remaining state.
pub(super) mod live;

use super::{
    Checked, Diagnostic, Ty, backend, binary_fields, fields, invalid, operation_target,
    related::builtin, runtime, typed_vote, valid_name,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

pub(super) struct Page {
    pub dispatch: String,
    pub authority: String,
    pub report: Value,
}

fn input_name(name: &str) -> bool {
    name.len() <= 48
        && valid_name(name)
        && !name.contains('/')
        && !matches!(
            name,
            "csrf"
                | "version"
                | "token"
                | "id"
                | "key"
                | "action"
                | "submit"
                | "method"
                | "target"
                | "enctype"
                | "reset"
        )
}

pub(super) fn check(
    app: &Checked,
    visible: &BTreeMap<String, Ty>,
    base: &str,
    ui: &aiv_transition::Ui,
) -> Result<Page, Diagnostic> {
    let aiv_transition::Ui {
        view,
        update,
        row,
        shared,
        multiline,
        compatibility,
    } = ui;
    let bad_view = || {
        invalid(
            "view in the form of the page requires an exported pure (Projection) -> ui.Node operation. Import aiv/ui.",
        )
    };
    let bad_update = || {
        invalid(
            "update in the form of the page requires an exported pure (Projection, Form) -> Projection operation with the same nominal projection as view.",
        )
    };
    let (render, render_target) = operation_target(app, view).ok_or_else(bad_view)?;
    let (apply, apply_target) = operation_target(app, update).ok_or_else(bad_update)?;
    let [state] = render.arguments.as_slice() else {
        return Err(bad_view());
    };
    let [prior, form] = apply.arguments.as_slice() else {
        return Err(bad_update());
    };
    let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
    let is_node = |t| matches!(ty(t), Ty::Named(_, m, n, args) if m == "aiv/ui" && n == "Node" && args.is_empty());
    if !is_node(&render.return_type) {
        return Err(bad_view());
    }
    let projection = ty(&state.type_);
    if ty(&prior.type_) != projection || ty(&apply.return_type) != projection {
        return Err(bad_update());
    }
    let member_record = |projection: &Ty| {
        let shape = typed_vote::web_record(projection, &app.modules)?;
        let selected = fields(app, projection);
        for (field, t) in &selected {
            if visible.get(field) != Some(t) {
                return Err(Diagnostic::project(
                    "H002",
                    format!(
                        "The page cannot select {field}. Use a member field with the same nominal type as the stored record."
                    ),
                ));
            }
        }
        Ok((shape, selected))
    };
    let (shape, selected) = member_record(&projection)?;
    let form = ty(&form.type_);
    let request = typed_vote::web_record(&form, &app.modules)?;
    let inputs = fields(app, &form);
    if !(1..=16).contains(&inputs.len())
        || inputs
            .iter()
            .any(|(name, t)| !input_name(name) || !matches!(builtin(t, "String"), Some([])))
    {
        return Err(invalid(
            "Use 1 to 16 String fields in the form of the page. Match [a-z][a-z0-9_]{0,47} and omit csrf, version, token, id, key, action, submit, method, target, enctype and reset.",
        ));
    }

    if *shared && selected != inputs {
        return Err(invalid(
            "Shared forms need exactly the same String fields as the member projection.",
        ));
    }
    let mut areas = BTreeMap::new();
    for name in multiline {
        let Some(t) = inputs.get(name) else {
            return Err(invalid("multiline in the form of the page names only inputs of its form."));
        };
        if areas.insert(name.clone(), t.clone()).is_some() {
            return Err(invalid("Declare each multiline form field once."));
        }
    }
    let lines = binary_fields(&areas);
    let keys = binary_fields(&selected);
    let names = binary_fields(&inputs);
    let mut dispatch = format!(
        "-define(AIV_SSR, true).
ssr_fields() -> [{keys}].
ssr_inputs() -> [{names}].
ssr_shared() -> {shared}.
ssr_multiline() -> [{lines}].
ssr_view(Value) ->
    {render_target}(web_project({shape}, Value)).
ssr_update(Value, Form) ->
    Projected = web_project({shape}, Value),
    Input = decode_record({request}, Form),
    web_encode({shape}, {apply_target}(Projected, Input)).
"
    );

    let listed = match row {
        None => None,
        Some(operation) => {
            let bad_row = || {
                invalid(
                    "row in the form of the page requires an exported pure (Projection) -> ui.Node operation. Import aiv/ui.",
                )
            };
            let (handler, target) = operation_target(app, operation).ok_or_else(bad_row)?;
            let [item] = handler.arguments.as_slice() else {
                return Err(bad_row());
            };
            if !is_node(&handler.return_type) {
                return Err(bad_row());
            }
            let (shape, selected) = member_record(&ty(&item.type_))?;
            let keys = binary_fields(&selected);
            writeln!(
                dispatch,
                "-define(AIV_SSR_ROWS, true).
ssr_rows() -> true.
ssr_row_fields() -> [{keys}].
ssr_row(Value) -> {target}(web_project({shape}, Value))."
            )
            .unwrap();
            Some((operation, selected))
        }
    };

    // Only the shared form host ships the browser target. Encode the
    // asset as data, outside Erlang source syntax, and bind it to the grant.
    if *shared {
        let client = [
            live::browser_policy()?.as_str(),
            include_str!("../../../../packages/ui/src/draft.mjs"),
            include_str!("../../../../packages/ui/src/cursors.mjs"),
            include_str!("../../../../packages/ui/src/browser.mjs"),
        ]
        .join("\n");
        if client.len() >= 262144 {
            return Err(invalid("The browser module exceeds its delivery limit."));
        }
        dispatch.push_str("ssr_browser() -> binary:decode_hex(<<\"");
        for byte in client.as_bytes() {
            write!(dispatch, "{byte:02x}").unwrap();
        }
        dispatch.push_str("\">>).\n");
    } else {
        dispatch.push_str("ssr_browser() -> <<>>.\n");
    }

    // A changed helper can change the page or write without changing a
    // signature. Bind the emitted code in stable module order to the grant.
    let mut authority = format!("aiv/ssr/v2\n{dispatch}");
    for (name, module) in app.modules.iter().chain(&app.builtins) {
        let hash = runtime::shape_id(&backend::generate(module, &app.effects));
        writeln!(authority, "{name} {hash}").unwrap();
    }
    // Without a list the grant above stays identical to earlier Kits.
    if listed.is_none() {
        dispatch.push_str("ssr_rows() -> false.\nssr_row_fields() -> [].\nssr_row(_) -> empty.\n");
    }
    // Presentation does not change grants. Reserve room for a three-way
    // review or adjacent single-line controls. The view determines adjacency.
    let wide = *shared || inputs.len() - areas.len() >= 2;
    writeln!(dispatch, "ssr_wide() -> {wide}.").unwrap();
    let compatibility = match compatibility {
        aiv_transition::UiCompatibility::Baseline => "baseline",
        aiv_transition::UiCompatibility::Modern => {
            dispatch.push_str("-define(AIV_SSR_MODERN, true).\n");
            "modern"
        }
    };
    let path = format!("{base}/{{key}}/ui");
    let mut report = json!({
        "path":path, "transport":"https", "authentication":"cookie",
        "stylesheet":format!("{base}/ui/style.css"), "postgres":"embedded",
        "view":view, "update":update, "compatibility":compatibility,
        "shared":shared, "multiline":areas.keys().collect::<Vec<_>>(),
        "writers":if *shared { json!(["owner","editor"]) } else { json!(["owner"]) },
        "merge_window":if *shared { super::EDIT_WINDOW } else { 0 },
        "fields":selected.keys().collect::<Vec<_>>(), "inputs":inputs.keys().collect::<Vec<_>>(),
        "routes":[
            {"method":"GET","path":path},
            {"method":"POST","path":path},
            {"method":"POST","path":format!("{path}/login")},
            {"method":"POST","path":format!("{path}/logout")}
        ]
    });
    if let Some((operation, selected)) = listed {
        report["rows"] = json!({
            "path":base, "row":operation, "fields":selected.keys().collect::<Vec<_>>(),
            "order":"key", "page_size":super::COLLECTION_DEFAULT
        });
        report["routes"].as_array_mut().unwrap().extend([
            json!({"method":"GET","path":base}),
            json!({"method":"POST","path":format!("{base}/ui/login")}),
            json!({"method":"POST","path":format!("{base}/ui/logout")}),
        ]);
    }
    if *shared {
        let script = format!("{base}/ui/live.mjs");
        report["live"] = json!({
            "stream": "text/event-stream", "script": script, "updates": "committed",
            "cursor_unit": "utf16", "draft_scope": "session-tab", "draft_ttl_seconds": 900
        });
        report["routes"].as_array_mut().unwrap().extend([
            json!({"method":"GET","path":script}),
            json!({"method":"POST","path":format!("{path}/live")}),
            json!({"method":"POST","path":format!("{path}/cursor")}),
        ]);
    }
    Ok(Page {
        dispatch,
        authority,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    /// The service of the example as the Kit joins its forms.
    fn tasks() -> String {
        project::config(std::path::Path::new("../../examples/tasks")).unwrap()
    }
    const HANDLERS: &str = r#"
[modules.helper]
exports = ["label"]
[modules.screen]
exports = ["view", "update"]
imports = ["domain", "aiv/ui", "helper"]
[web.ui]
view = "screen.view"
update = "screen.update"
"#;
    const SCREEN: &str =
        "view item Projection = Text(style: \"heading\", value: helper.label(item.title))
update item Projection form Form = Projection(form.caption)";
    const TYPES: &str = "Projection(title String)
Alternate(title String)
Form(caption String)
Plain(style String, value String)";
    const HELPER: &str = "label title String = title";

    fn compile(
        config: &str,
        types: &str,
        screen: &str,
        helper: &str,
    ) -> Result<Checked, Diagnostic> {
        let mut sources = project::load(std::path::Path::new("../../examples/tasks"))?;
        sources
            .get_mut("domain")
            .unwrap()
            .push_str(&format!("\n{types}"));
        sources.insert("screen".into(), screen.into());
        sources.insert("helper".into(), helper.into());
        project::check_config(config, &mut sources, &Default::default())
    }

    /// Compile the generated host and evaluate a probe with every function exported.
    #[cfg(feature = "server")]
    fn run_host(app: &Checked, probe: &str) {
        let dir = tempfile::tempdir().unwrap();
        runtime::compile(app, dir.path()).unwrap();
        let probe = format!(
            "{{ok,aiv_entry,Bin}} = compile:file(\"aiv_entry.erl\", [binary,export_all]),
             {{module,aiv_entry}} = code:load_binary(aiv_entry, \"aiv_entry.erl\", Bin),
             {probe} halt()."
        );
        let args = ["-noshell".into(), "-eval".into(), probe.into()];
        runtime::tool(app, "erl", dir.path(), &args).unwrap();
    }

    fn reject(config: &str, types: &str, screen: &str, expected: &str) {
        let error = compile(config, types, screen, HELPER)
            .err()
            .expect("invalid UI accepted");
        assert_eq!(error.code, expected, "{error:?}");
    }

    #[test]
    fn only_a_guarded_single_resource_can_reserve_the_ui_routes() {
        let config = tasks() + HANDLERS;
        for invalid in [
            config.replace("[postgres]\nrole = \"aiv_tasks\"", ""),
            config.replace("[access]", "[access]\npublish = 'status'\nminimum = 2"),
            config.replace("[web.post]", "[web.post]\nui = 'task.estimate'"),
            config.replace("collection = false", "collection = true"),
            config.replace("collection = false", "collection = true\nowned = 2"),
            config.replace("[web]", "[web]\nrecords.entry.create = 'task.create'"),
            config.replace("[web]", "[web]\ncollections.notes.limit = 8"),
            config.replace("[postgres]", "[postgres]\nshards = ['a', 'b']"),
            config.replace("screen.view", "screen.missing"),
            config.replace("screen.update", "screen.update/other"),
            config.replace("screen.view", "screen.view'"),
            config.replace("screen.view", "screen.update"),
            config.replace("screen.update", "screen.view"),
            config.replace("exports = [\"view\", \"update\"]", "exports = [\"view\"]"),
        ] {
            reject(&invalid, TYPES, SCREEN, "H001");
        }
        for invalid in [
            config.replace("view = \"screen.view\"", ""),
            config.replace("update = \"screen.update\"", ""),
            format!("{config}extra = 'screen.extra'"),
        ] {
            reject(&invalid, TYPES, SCREEN, "A000");
        }
        // A pre-existing query named ui stays available without a page.
        let legacy = tasks().replace("estimate =", "ui =");
        let mut sources = project::load(std::path::Path::new("../../examples/tasks")).unwrap();
        let app = project::check_config(&legacy, &mut sources, &Default::default()).unwrap();
        let web = app.web.as_ref().unwrap();
        assert_eq!(web.report["queries"]["ui"]["operation"], "task.estimate");
        assert!(web.report.get("ui").is_none());
        assert!(web.spec.get("x-aiv-ui").is_none());
        #[cfg(feature = "server")]
        assert!(!web.dispatch.contains("AIV_SSR"));
    }

    #[test]
    fn page_requires_exact_nominal_types_and_member_visibility() {
        let config = tasks() + HANDLERS;
        for screen in [
            SCREEN.replace("Text", "Plain"),
            SCREEN.replace("update item Projection", "update item Alternate"),
            SCREEN.replace("Projection(form.caption)", "Alternate(form.caption)"),
        ] {
            reject(&config, TYPES, &screen, "H001");
        }
        let impure = config
            .replace("[modules.screen]", "[modules.screen]\ngrants = ['Print']")
            .replace("\"helper\"]", "\"helper\", \"aiv/console\"]");
        reject(
            &impure,
            TYPES,
            &SCREEN.replace(
                "form Form = ",
                "form Form!Print =\n  _ = print(\"unexpected\")\n  ",
            ),
            "P420",
        );
        let fixed = "view item Projection = Text(style: \"heading\", value: \"page\")\nupdate item Projection form Form = item";
        for field in [
            "notes String",
            "absent String",
            "effort String",
            "status String",
        ] {
            reject(
                &config,
                &TYPES.replace("Projection(title String)", &format!("Projection({field})")),
                fixed,
                "H002",
            );
        }
        reject(
            &config.replace("title = \"member\"", "title = \"editor\""),
            TYPES,
            SCREEN,
            "H002",
        );
    }

    #[test]
    fn form_is_closed_bounded_and_excludes_browser_and_host_controls() {
        let config = tasks() + HANDLERS;
        let fixed = SCREEN.replace("Projection(form.caption)", "item");
        let fields = |s: &str| TYPES.replace("caption String", s);
        for name in [
            "csrf", "version", "token", "id", "key", "action", "submit", "method", "target",
            "enctype", "reset",
        ] {
            reject(&config, &fields(&format!("{name} String")), &fixed, "H001");
        }
        for field in [
            "caption Int",
            "caption Result(String, Nil)",
            "caption Projection",
        ] {
            reject(&config, &fields(field), &fixed, "H001");
        }
        let inputs = |n: usize| {
            (0..n)
                .map(|i| format!("n_{i} String"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        compile(&config, &fields(&inputs(16)), &fixed, HELPER).unwrap();
        reject(&config, &fields(&inputs(17)), &fixed, "H001");
        compile(
            &config,
            &fields(&format!("{} String", "a".repeat(48))),
            &fixed,
            HELPER,
        )
        .unwrap();
        reject(
            &config,
            &fields(&format!("{} String", "a".repeat(49))),
            &fixed,
            "H001",
        );
        reject(
            &config,
            &TYPES.replace("Form(caption String)", "Form = Form"),
            &fixed,
            "D004",
        );
        for name in ["", "a/b", "_field", "1a", "X", "é", "a-b", "a\""] {
            assert!(!input_name(name));
        }
    }

    #[test]
    fn editor_authority_and_line_breaks_are_explicit_and_bound_to_the_policy() {
        let config = tasks() + HANDLERS;
        reject(&format!("{config}shared=true"), TYPES, SCREEN, "H001");
        for bad in ["['notes']", "['caption','caption']", "['csrf']"] {
            reject(&format!("{config}multiline={bad}"), TYPES, SCREEN, "H001");
        }
        let types = TYPES.replace("caption String", "title String");
        let view = SCREEN.replace("form.caption", "form.title");
        let check =
            |extra: &str| compile(&format!("{config}{extra}"), &types, &view, HELPER).unwrap();
        let private = check("");
        let shared = check("shared=true");
        let area = check("shared=true\nmultiline=['title']");
        let policy = |app: &Checked| app.gate.as_ref().unwrap().digest.clone();
        let report = |app: &Checked| app.web.as_ref().unwrap().report["ui"].clone();
        assert!(report(&private).get("live").is_none());
        assert_eq!(report(&shared)["live"]["cursor_unit"], "utf16");
        assert_eq!(report(&shared)["routes"].as_array().unwrap().len(), 7);
        assert_eq!(report(&private)["writers"], json!(["owner"]));
        assert_eq!(report(&shared)["writers"], json!(["owner", "editor"]));
        assert_eq!(report(&area)["multiline"], json!(["title"]));
        assert_ne!(policy(&private), policy(&shared));
        assert_ne!(policy(&area), policy(&shared));
        assert_eq!(
            runtime::storage_shape(&private),
            runtime::storage_shape(&area)
        );
    }

    #[test]
    fn ui_code_including_helpers_changes_authority_but_preserves_storage() {
        let config = tasks() + HANDLERS;
        let app = compile(&config, TYPES, SCREEN, HELPER).unwrap();
        let web = app.web.as_ref().unwrap();
        let page = &web.report["ui"];
        assert_eq!(web.spec["x-aiv-ui"], *page);
        assert_eq!(page["authentication"], "cookie");
        assert_eq!(page["transport"], "https");
        assert_eq!(page["inputs"], json!(["caption"]));
        assert_eq!(page["fields"], json!(["title"]));
        assert_eq!(
            page["routes"],
            json!([
                {"method":"GET","path":"/tasks/{key}/ui"},
                {"method":"POST","path":"/tasks/{key}/ui"},
                {"method":"POST","path":"/tasks/{key}/ui/login"},
                {"method":"POST","path":"/tasks/{key}/ui/logout"}
            ])
        );
        assert!(web.spec["paths"].get("/tasks/{key}/ui").is_none());
        let policy = |app: &Checked| app.gate.as_ref().unwrap().digest.clone();
        let original = policy(&app);
        assert_eq!(
            original,
            policy(&compile(&config, TYPES, SCREEN, HELPER).unwrap())
        );
        for other in [
            compile(&config, TYPES, SCREEN, "label title String = \"new\"").unwrap(),
            compile(
                &config,
                TYPES,
                &SCREEN.replace("Projection(form.caption)", "item"),
                HELPER,
            )
            .unwrap(),
            compile(
                config.split_once("[web.ui]").unwrap().0,
                TYPES,
                SCREEN,
                HELPER,
            )
            .unwrap(),
        ] {
            assert_ne!(original, policy(&other));
            assert_eq!(runtime::storage_shape(&app), runtime::storage_shape(&other));
        }
    }

    #[test]
    fn a_row_is_a_pure_member_view_bound_to_the_policy() {
        let config = (tasks() + HANDLERS)
            .replace("[\"view\", \"update\"]", "[\"view\", \"update\", \"row\"]");
        let screen =
            format!("{SCREEN}\nrow item Alternate = Text(style: \"heading\", value: item.title)");
        let listed = format!("{config}row = 'screen.row'");
        let app = compile(&listed, TYPES, &screen, HELPER).unwrap();
        let page = &app.web.as_ref().unwrap().report["ui"];
        assert_eq!(
            page["rows"],
            json!({"path":"/tasks","row":"screen.row","fields":["title"],"order":"key","page_size":20})
        );
        assert_eq!(page["routes"].as_array().unwrap().len(), 7);
        assert_eq!(page["routes"][4], json!({"method":"GET","path":"/tasks"}));
        // Declaring the route changes authority. Exporting a function does not
        // publish one, and the JSON listing stays closed.
        let web = app.web.as_ref().unwrap();
        assert!(web.report.get("collection").is_none());
        assert!(web.spec["paths"].get("/tasks").is_none());
        let policy = |app: &Checked| app.gate.as_ref().unwrap().digest.clone();
        let single = compile(&config, TYPES, &screen, HELPER).unwrap();
        assert!(
            single.web.as_ref().unwrap().report["ui"]
                .get("rows")
                .is_none()
        );
        assert_ne!(policy(&app), policy(&single));
        assert_eq!(
            runtime::storage_shape(&app),
            runtime::storage_shape(&single)
        );

        for operation in ["screen.missing", "screen.update", "row", "screen.row'"] {
            let bad = config.clone() + &format!("row = \"{operation}\"");
            reject(&bad, TYPES, &screen, "H001");
        }
        let text = screen.replace("Text(style: \"heading\", value: item.title)", "item.title");
        reject(&listed, TYPES, &text, "H001");
        for field in ["notes String", "absent String"] {
            let types = TYPES.replace("Alternate(title String)", &format!("Alternate({field})"));
            let fixed = screen.replace("item.title)", "\"fixed\")");
            let fixed = fixed.replace("helper.label(\"fixed\")", "helper.label(item.title)");
            reject(&listed, &types, &fixed, "H002");
        }
        for name in ["login", "logout"] {
            let taken = listed.replace(
                "[web.post]",
                &format!("[web.post]\n{name} = 'task.estimate'"),
            );
            reject(&taken, TYPES, &screen, "H001");
            compile(
                &taken.replace("row = 'screen.row'", ""),
                TYPES,
                &screen,
                HELPER,
            )
            .unwrap();
        }
    }

    #[cfg(feature = "server")]
    #[test]
    fn slow_rows_show_their_keys_without_hiding_the_rest_of_the_page() {
        let root = std::path::Path::new("../../examples/catalog");
        let mut sources = project::load(root).unwrap();
        let screen = sources.get_mut("screen").unwrap();
        *screen = screen.replace("row entry ", "plain entry ")
            + r#"
spin n =
  n < 0 -> Empty
  _ -> spin(n + 1)

grow items = case items
  [] -> Empty
  _ -> grow([1, ..items])

row entry Summary = case entry.title
  "slow" -> spin(0)
  "large" -> grow([1])
  _ -> plain(entry)
"#;
        let app = project::check(root, &mut sources).unwrap();
        run_host(
            &app,
            r#"
            Good = fun(I) -> <<"Good ", (integer_to_binary(I))/binary, ".">> end,
            Key = fun(I) -> <<"k", (integer_to_binary(I))/binary>> end,
            Shown = fun(Html, Text) -> binary:match(Html, <<">", Text/binary, "<">>) =/= nomatch end,
            Rows = fun(Count, Title, Bad) ->
                [{Key(I), #{<<"stage">> => <<"draft">>, <<"title">> =>
                    case lists:member(I, Bad) of true -> Title; false -> Good(I) end}}
                 || I <- lists:seq(1, Count)]
            end,
            %% The real budget. A busy machine may also delay an ordinary row
            %% past its share, so require only what must always hold.
            Page = fun(Title, Bad) ->
                {Us, Html} = timer:tc(fun() -> iolist_to_binary(
                    aiv_entry:ssr_list_page(<<>>, Rows(20, Title, Bad), Key(20), <<"<footer></footer>">>))
                end),
                %% Twenty separate limits of one second would take twenty.
                true = Us < 5000000,
                20 = length(binary:matches(Html, <<"<li><a class=\"panel\" href=">>)),
                [{I, true, false} = {I, Shown(Html, Key(I)), Shown(Html, Title)} || I <- Bad],
                {_,_} = binary:match(Html, <<"<a rel=\"next\" href=\"/entries?after=k20\">">>)
            end,
            Page(<<"slow">>, []),
            Page(<<"slow">>, [1]),
            Page(<<"large">>, [10]),
            Page(<<"slow">>, lists:seq(1, 19)),
            Page(<<"slow">>, lists:seq(1, 20)),
            %% With two seconds per row, every ordinary title must be there.
            Titles = fun(Count, Title, Bad) ->
                Until = erlang:monotonic_time(millisecond) + Count * 2000,
                Html = iolist_to_binary(aiv_entry:ssr_list_items(Rows(Count, Title, Bad), Until)),
                [begin
                    Slow = lists:member(I, Bad),
                    {I, Slow} = {I, Shown(Html, Key(I))},
                    {I, Slow} = {I, not Shown(Html, Good(I))}
                 end || I <- lists:seq(1, Count)]
            end,
            Titles(20, <<"large">>, [10]),
            %% Slow rows use only their own share, so the last row still renders.
            Titles(3, <<"slow">>, [1, 2]),
            "#,
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn generated_list_routes_and_pages_need_no_listener_or_script() {
        let load = |root: &str| {
            let root = std::path::Path::new(root);
            project::check(root, &mut project::load(root).unwrap()).unwrap()
        };
        run_host(
            &load("../../examples/catalog"),
            r#"
            Route = fun aiv_entry:ssr_route/1,
            {list, <<>>} = Route(<<"/entries">>),
            {list, <<"a.1">>} = Route(<<"/entries?after=a.1">>),
            {login, {list, <<>>}} = Route(<<"/entries/ui/login">>),
            {login, {list, <<"a.1">>}} = Route(<<"/entries/ui/login?after=a.1">>),
            {logout, {list, <<>>}} = Route(<<"/entries/ui/logout">>),
            <<"/entries">> = aiv_entry:ssr_home({list, <<>>}),
            <<"/entries?after=a.1">> = aiv_entry:ssr_home({list, <<"a.1">>}),
            [{'EXIT', _} = (catch aiv_entry:ssr_path({list, K})) || K <- [<<"..">>, <<"a\r\nb">>, <<"a%0D">>]],
            {page, <<"ui">>} = Route(<<"/entries/ui/ui">>),
            css = Route(<<"/entries/ui/style.css">>),
            [api = Route(P) || P <- [<<"/entries/a">>, <<"/entries?limit=5">>, <<"/entries?after=">>,
                                     <<"/entries/">>, <<"/entries/ui">>, <<"/entriesx">>]],
            [<<"stage">>, <<"title">>] = aiv_entry:ssr_row_fields(),
            Row = fun(Key, Title) -> {Key, #{<<"title">> => Title, <<"stage">> => <<"draft">>}} end,
            Page = fun(After, Rows, Next) ->
                iolist_to_binary(aiv_entry:ssr_list_page(After, Rows, Next, <<"<footer></footer>">>))
            end,
            %% The second row exceeds its text budget and the third is not text.
            Html = Page(<<>>, [Row(<<"a">>, <<"<script>x</script>">>),
                               Row(<<"b">>, binary:copy(<<"y">>, 5000)), Row(<<"c">>, <<0>>)], <<"c">>),
            Links = [K || [K] <- element(2, re:run(Html, <<"<li><a class=\"panel\" href=\"/entries/([a-z]+)/ui\">">>,
                                                   [global, {capture, all_but_first, binary}]))],
            [<<"a">>, <<"b">>, <<"c">>] = Links,
            %% Allow ample time, so a busy machine cannot replace the title.
            Until = erlang:monotonic_time(millisecond) + 30000,
            Safe = iolist_to_binary(aiv_entry:ssr_list_items([Row(<<"a">>, <<"<script>x</script>">>)], Until)),
            {_,_} = binary:match(Safe, <<"&lt;script&gt;x&lt;/script&gt;">>),
            {_,_} = binary:match(Html, <<"<p class=\"hint\">b</p>">>),
            {_,_} = binary:match(Html, <<"<p class=\"hint\">c</p>">>),
            {_,_} = binary:match(Html, <<"<a rel=\"next\" href=\"/entries?after=c\">">>),
            [_] = binary:matches(Html, <<"<h1">>),
            {_,_} = binary:match(Html, <<"<title>Records</title>">>),
            nomatch = binary:match(Html, [<<"<script">>, <<"rel=\"first\"">>, <<"yyy">>]),
            Last = Page(<<"c">>, [Row(<<"d">>, <<"D">>)], null),
            {_,_} = binary:match(Last, <<"<a rel=\"first\" href=\"/entries\">">>),
            nomatch = binary:match(Last, <<"rel=\"next\"">>),
            Empty = Page(<<>>, [], null),
            {_,_} = binary:match(Empty, <<"No records.">>),
            nomatch = binary:match(Empty, <<"<nav">>),
            {_,_} = binary:match(aiv_entry:ssr_css(), <<".rows">>),
            {_,_} = binary:match(iolist_to_binary(aiv_entry:ssr_back()), <<"href=\"/entries\"">>),
            "#,
        );
        // A single-record service has none of these routes, links or styles.
        run_host(
            &load("../../examples/editor"),
            r#"
            [api = aiv_entry:ssr_route(P) || P <- [<<"/pages">>, <<"/pages?after=a">>,
                                                   <<"/pages/ui/login">>, <<"/pages/ui/login?after=a">>,
                                                   <<"/pages/ui/logout">>]],
            [] = aiv_entry:ssr_back(),
            nomatch = binary:match(aiv_entry:ssr_css(), <<".rows">>),
            "#,
        );
    }

    /// An owner can store text through the JSON interface that no form can send.
    #[cfg(feature = "server")]
    #[test]
    fn saving_a_page_keeps_the_values_that_its_form_cannot_hold() {
        let root = std::path::Path::new("../../examples/editor");
        let mut sources = project::load(root).unwrap();
        // This update changes even a field that the person could not edit.
        let screen = sources.get_mut("screen").unwrap();
        *screen = screen.replace("title: edit.title,", "title: edit.title <> \"!\",");
        let app = project::check(root, &mut sources).unwrap();
        run_host(
            &app,
            r#"
            persistent_term:put(aiv_browser_hash, <<"hash">>),
            Stored = #{<<"title">> => <<"one\ttwo">>, <<"body">> => <<"text">>, <<"stage">> => <<"gone">>},
            {200, {ui, live_html, [], Page}} = aiv_entry:ssr_editor(<<"localhost">>, <<"/pages/a/ui">>,
                <<"secret">>, 3, Stored, [], true, []),
            Html = iolist_to_binary(Page),
            2 = length(binary:matches(Html, <<"class=\"kept\"">>)),
            nomatch = binary:match(Html, [<<" name=\"title\"">>, <<" name=\"stage\"">>]),
            {_,_} = binary:match(Html, <<" name=\"body\"">>),
            %% The browser sends the only field that has a control.
            Form = #{<<"body">> => <<"new">>},
            {Given, Kept} = aiv_entry:ssr_complete(Stored, Form),
            Given = maps:merge(Stored, Form),
            Given = aiv_entry:ssr_apply(Stored, Given, Kept),
            %% A field with a control cannot be absent.
            refused = try aiv_entry:ssr_complete(Stored, #{}) catch _:_ -> refused end,
            %% The update still decides about a field that the person sent.
            Plain = Stored#{<<"title">> => <<"one">>, <<"stage">> => <<"draft">>},
            {Plain, None} = aiv_entry:ssr_complete(Plain, Plain),
            #{<<"title">> := <<"one!">>} = aiv_entry:ssr_apply(Plain, Plain, None),
            "#,
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn generated_page_dispatch_projects_reads_and_writes_without_a_listener() {
        let app = compile(&(tasks() + HANDLERS), TYPES, SCREEN, HELPER).unwrap();
        assert!(
            app.web
                .as_ref()
                .unwrap()
                .dispatch
                .contains("-define(AIV_SSR, true).")
        );
        let dir = tempfile::tempdir().unwrap();
        runtime::compile(&app, dir.path()).unwrap();
        let probe = r#"
            {ok,aiv_entry,Bin} = compile:file("aiv_entry.erl", [binary,export_all]),
            {module,aiv_entry} = code:load_binary(aiv_entry, "aiv_entry.erl", Bin),
            [<<"title">>] = aiv_entry:ssr_fields(),
            [<<"caption">>] = aiv_entry:ssr_inputs(),
            V = #{<<"title">> => <<"old">>, <<"notes">> => <<"hidden">>},
            F = #{<<"caption">> => <<"new">>},
            {text,<<"heading">>,<<"old">>} = aiv_entry:ssr_view(V),
            true = (#{<<"title">> => <<"new">>} =:= aiv_entry:ssr_update(V,F)),
            bad_record = (catch aiv_entry:ssr_update(V,F#{<<"notes">> => <<"x">>})),
            bad_record = (catch aiv_entry:ssr_update(V,#{})),
            bad_record = (catch aiv_entry:ssr_update(V,#{<<"caption">> => 1})),
            halt().
        "#;
        runtime::tool(
            &app,
            "erl",
            dir.path(),
            &["-noshell".into(), "-eval".into(), probe.into()],
        )
        .unwrap();
    }
}
