//! Expand a protected selection in the domain AST. The only possible source
//! is the service's stored record. Neither field access nor a new readable
//! field can contribute a label. Normal inference and web checks still run.
use crate::Diagnostic;
use aiv_core::{
    ast::{
        Definition, TargetedDefinition, TypeAst, UntypedModule,
        visit::{self, Visit},
    },
    type_::{Type, build_prelude},
    uid::UniqueIdGenerator,
};
use std::collections::{BTreeMap, BTreeSet};

// A query must never supply a missing type in the stored record or change
// the meaning of an existing annotation, even inside a list or another type.
struct DomainNames<'a>(BTreeSet<&'a str>);

impl<'a> Visit<'a> for DomainNames<'a> {
    fn visit_type_ast(&mut self, ast: &'a TypeAst, inferred: Option<std::sync::Arc<Type>>) {
        if let TypeAst::Constructor(t) = ast
            && let Some(name) = t.name.name()
        {
            self.0.insert(name);
        }
        visit::visit_type_ast(self, ast, inferred);
    }
}

fn record_name<'a>(service: &'a UntypedModule, name: &str) -> Result<(&'a str, u32), Diagnostic> {
    let Some(function) = service
        .definitions
        .iter()
        .find_map(|item| match &item.definition {
            Definition::Function(f) if f.name.as_ref().is_some_and(|(_, n)| n == name) => Some(f),
            _ => None,
        })
    else {
        return Err(Diagnostic::project(
            "H005",
            format!(
                "Missing equation {}.{name} for the query contract.",
                service.name
            ),
        ));
    };
    let argument = match (name, function.arguments.as_slice()) {
        ("main", [_, state, _] | [state]) => state,
        (_, [view, _]) if name != "main" => view,
        _ => {
            return Err(Diagnostic::at(
                "H005",
                &service.name,
                function.location.start,
                "Use a typed main and two parameters per query.",
            ));
        }
    };
    if let Some(TypeAst::Constructor(t)) = &argument.annotation
        && t.arguments.is_empty()
        && t.name.module_name().is_some_and(|m| m == "domain")
        && let Some(n) = t.name.name()
    {
        return Ok((n, argument.location.start));
    }
    let repair = if name == "main" {
        "Name the stored domain record on the proposal in main."
    } else {
        "Name a fresh domain record on the first query parameter. Keep its fields in the form of the query."
    };
    Err(Diagnostic::at(
        "H005",
        &service.name,
        argument.location.start,
        repair,
    ))
}

/// Whether the first parameter names a type that the program declares outside domain.
fn foreign(service: &UntypedModule, name: &str) -> bool {
    let own = |t: &str| {
        let mut all = service.definitions.iter();
        all.any(|item| matches!(&item.definition, Definition::CustomType(own) if own.name == t))
    };
    let elsewhere = |ast: &TypeAst| match ast {
        TypeAst::Constructor(t) => match t.name.module_name() {
            Some(module) => module != "domain",
            None => t.name.name().is_some_and(|name| own(name)),
        },
        _ => false,
    };
    service.definitions.iter().any(|item| {
        let Definition::Function(f) = &item.definition else {
            return false;
        };
        let own = f.name.as_ref().is_some_and(|(_, n)| n == name);
        let first = f.arguments.first().and_then(|arg| arg.annotation.as_ref());
        own && first.is_some_and(elsewhere)
    })
}

/// `routes` has the operation of each route with the fields that it reads.
pub(crate) fn project(
    entry: &str,
    parsed: &mut BTreeMap<String, UntypedModule>,
    routes: &[(&str, &str, &Vec<String>)],
) -> Result<(), Diagnostic> {
    // A program can declare the views itself, in any module. Only a name that
    // nobody declared is made here, beside the stored record.
    let Some(domain) = parsed.get("domain") else {
        return Ok(());
    };
    let declared = |view: &str| {
        domain.definitions.iter().any(|item| {
            matches!(&item.definition, Definition::CustomType(t) if t.name == view)
        })
    };
    let mut wanted = Vec::new();
    for (module, function, selection) in routes {
        let Some(service) = parsed.get(*module) else {
            continue;
        };
        if foreign(service, function) {
            continue;
        }
        let (view, at) = record_name(service, function)?;
        if !declared(view) {
            wanted.push((*module, *function, view, at, *selection));
        }
    }
    if wanted.is_empty() {
        return Ok(());
    }
    // Resolve the names after binding [inputs].
    let service = &parsed[entry];
    let (state, at) = record_name(service, "main")?;
    let prelude = build_prelude(&UniqueIdGenerator::new());
    let mut taken = DomainNames(
        prelude
            .types
            .keys()
            .chain(prelude.values.keys())
            .map(|n| n.as_str())
            .collect(),
    );
    let mut source = None;
    for item in &domain.definitions {
        if let Definition::CustomType(t) = &item.definition {
            taken.0.insert(&t.name);
            for constructor in &t.constructors {
                taken.0.insert(&constructor.name);
                for field in &constructor.arguments {
                    taken.visit_type_ast(&field.ast, None);
                }
            }
            if t.name == state && t.parameters.is_empty() && t.constructors.len() == 1 {
                source = Some(t);
            }
        }
    }
    let Some(source) = source else {
        return Err(Diagnostic::at(
            "H005",
            entry,
            at,
            format!("Declare domain.{state} as a single concrete record before selecting fields."),
        ));
    };
    let fields: BTreeMap<_, _> = source.constructors[0]
        .arguments
        .iter()
        .filter_map(|arg| Some((arg.label.as_ref()?.1.as_str(), arg)))
        .collect();
    let mut template = source.clone();
    template.constructors[0].arguments = Vec::new();
    let mut generated = Vec::new();
    for (module, route, view, at, selection) in wanted {
        if !taken.0.insert(view) {
            return Err(Diagnostic::at(
                "H005",
                module,
                at,
                format!(
                    "Route {route} generates domain.{view}. Choose a fresh name outside the domain and prelude."
                ),
            ));
        }
        // Keep field annotations, nested nominal references and source spans.
        // Selection order is the constructor ABI, independent of domain order.
        let mut record = template.clone();
        record.name = view.into();
        let constructor = &mut record.constructors[0];
        constructor.name = record.name.clone();
        for label in selection {
            let Some(&field) = fields.get(label.as_str()) else {
                return Err(Diagnostic::project(
                    "H002",
                    format!(
                        "Route {route} cannot select {label} from domain.{state}. Use an existing member field."
                    ),
                ));
            };
            constructor.arguments.push(field.clone());
        }
        generated.push(TargetedDefinition {
            definition: Definition::CustomType(record),
            target: None,
        });
    }
    parsed
        .get_mut("domain")
        .unwrap()
        .definitions
        .extend(generated);
    // The host reads these annotations. Like the types of [inputs], they take the place
    // of their parameter, so P010 never calls them needless.
    for (name, module) in parsed.iter_mut() {
        for item in &mut module.definitions {
            if let Definition::Function(fun) = &mut item.definition
                && let Some((_, own)) = &fun.name
            {
                let query = routes.iter().any(|(m, f, _)| m == name && *f == own.as_str());
                let index = match (own.as_str(), fun.arguments.len()) {
                    ("main", 3) if name == entry => 1,
                    ("main", _) if name == entry => 0,
                    _ if query && !fun.arguments.is_empty() => 0,
                    _ => continue,
                };
                let place = fun.arguments[index].location;
                if let Some(TypeAst::Constructor(t)) = &mut fun.arguments[index].annotation {
                    t.location = place;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn generated_dispatch_runs_the_checked_queries_without_a_listener() {
    use crate::{project, runtime};
    // Expose the private codec only in memory in this test VM. Leave both
    // the packaged program and production module exports untouched.
    let probe = r#"
        {ok,aiv_entry,Bin} = compile:file("aiv_entry.erl", [binary,export_all]),
        {module,aiv_entry} = code:load_binary(aiv_entry, "aiv_entry.erl", Bin),
        Query = fun(Name, Record, Request) ->
            Fields = aiv_entry:web_query_fields(Name),
            aiv_entry:web_query(Name, maps:with(Fields, Record), Request)
        end,
        Track = <<"track">>,
        [<<"delivery">>,<<"events">>,<<"reference">>] = aiv_entry:web_query_fields(Track),
        Depot = #{<<"zone">> => 1},
        Scan = #{<<"location">> => Depot, <<"time">> => 7},
        Body = #{<<"reference">> => <<"abc">>},
        V = Body#{<<"events">> => [null, Scan], <<"delivery">> => null, <<"notes">> => <<"secret">>},
        #{<<"started">> := true, <<"delivered">> := false} = Query(Track, V, Body),
        #{<<"delivered">> := true} = Query(Track, V#{<<"delivery">> => Scan}, Body),
        {rejected,#{<<"field">> := <<"reference">>}} = Query(Track, V, #{<<"reference">> => <<"xyz">>}),
        Size = #{<<"width">> => 2, <<"height">> => 3},
        Parcel = V#{<<"origin">> => Depot, <<"destination">> => Depot,
                     <<"size">> => Size, <<"weight">> => 5, <<"fragile">> => true,
                     <<"priority">> => <<"Express">>},
        Carrier = Size#{<<"weight">> => 5, <<"fragile">> => true, <<"express">> => true, <<"local">> => true},
        #{<<"accepted">> := true} = Query(<<"fits">>, Parcel, Carrier),
        #{<<"accepted">> := false} = Query(<<"fits">>, Parcel, Carrier#{<<"weight">> => 4}),
        halt().
    "#;
    let root = std::path::Path::new("../../examples/shipments");
    let app = project::check(root, &mut project::load(root).unwrap()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let compiled = runtime::compile(&app, dir.path());
    if !cfg!(feature = "server") {
        assert_eq!(compiled.unwrap_err().code, "X107");
        return;
    }
    compiled.unwrap();
    runtime::tool(
        &app,
        "erl",
        dir.path(),
        &["-noshell".into(), "-eval".into(), probe.into()],
    )
    .unwrap();
}
