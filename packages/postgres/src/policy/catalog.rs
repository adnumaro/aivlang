//! One read-only query shared by deployment, live audit and v1 import.
//! Return only fixed findings. Database object names and definitions may
//! themselves contain untrusted or private data.
use super::{KEPT, OWNER, people, service, session_index};

/// Match both directions, including duplicate rows. Casting names to text
/// avoids truncating definitions to PostgreSQL's identifier length.
fn compare(message: &str, actual: &str, expected: &str) -> String {
    format!(
        "SELECT '{message}' WHERE EXISTS (
            WITH installed AS ({actual}), approved AS ({expected})
            (TABLE installed EXCEPT ALL TABLE approved)
            UNION ALL
            (TABLE approved EXCEPT ALL TABLE installed)
        )"
    )
}

pub(super) fn issues(
    schema: &str,
    role: &str,
    read_only: bool,
    projected: bool,
    guarded: bool,
    rows: bool,
    sessions: bool,
) -> String {
    let mut columns = vec![];
    let mut constraints = vec![];
    let mut indexes = vec![];
    let tables: Vec<_> = super::tables(projected, guarded, rows, sessions).collect();
    for (table, fields) in &tables {
        for (i, (column, ty, check)) in fields.iter().enumerate() {
            let collation = if *ty == "text" { "C" } else { "" };
            columns.push(format!(
                "('{table}', {}, '{column}', '{ty}', '{collation}')",
                i + 1
            ));
            let name = match *column {
                "storage_format" => super::FORMAT_CHECK.to_string(),
                _ => format!("{table}_{column}_check"),
            };
            constraints.push(format!("('{table}', '{name}', $$CHECK ({check})$$)"));
        }
    }
    for &(table, name, key) in super::keys(rows, guarded, sessions) {
        constraints.push(format!("('{table}', '{name}', '{key}')"));
        let (_, fields) = key.split_once('(').unwrap();
        indexes.push(format!(
            "('CREATE UNIQUE INDEX {name} ON {schema}.{table} USING btree ({fields}')"
        ));
    }

    if rows {
        let own = people::indexes(schema);
        indexes.extend(own.into_iter().map(|index| format!("('{index}')")));
    }
    indexes.extend(sessions.then(|| format!("('{}')", session_index(schema))));
    let named = |all: Vec<&str>| {
        let all: Vec<_> = all.iter().map(|name| format!("('{name}')")).collect();
        all.join(", ")
    };
    let all_tables = named(tables.iter().map(|(name, _)| *name).collect());
    let called_tables = named(tables.iter().map(|(name, _)| *name).filter(|name| super::called(name)).collect());
    let read_tables = named(
        tables
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| super::readable(name))
            .collect(),
    );
    let sequences = usize::from(rows);
    let relation_count = tables.len() + indexes.len() + sequences;
    let column_count = columns.len();
    // A partition of the history has its own check. In the other mode there is none,
    // so one would be an unexpected object.
    let (kinds, whole, inherits) = if rows {
        (
            "'r','p'",
            " WHERE NOT c.relispartition",
            " AND r.relname <> 'grant_history'",
        )
    } else {
        ("'r'", "", "")
    };
    // A verified split may only narrow the contract to disabled grants.
    // Preserve the exact comparison for all other constraints, including
    // lookalikes. The validation and enforcement checks below still apply.
    let fence = if guarded {
        " AND NOT (r.relname = 'contract' AND k.conname = 'aiv_split_fence'
          AND k.contype = 'c' AND pg_get_constraintdef(k.oid) = $$CHECK ((grant_digest = ''::text))$$)"
    } else {
        ""
    };
    let service = service(role);
    // A grant or a policy alone is drift, even if the other layer still
    // prevents writes. Match the exact set for each mode independently.
    let (append_grant, append_policy) = if rows {
        (
            "('kinds','SELECT'), ('records','SELECT'), ('tokens','SELECT'), ('grants','SELECT'), ",
            format!(
                "
                 UNION ALL
                 SELECT t, 'service_function', '*', ARRAY[n.nspowner], $call${0}$call$, $call${0}$call$, true
                 FROM ns n, (VALUES {called_tables}) tables(t)
                 UNION ALL
                 SELECT '{KEPT}', 'service_function', 'r', ARRAY[n.nspowner], $call${0}$call$, NULL, true FROM ns n
                 UNION ALL
                 SELECT '{KEPT}', 'service_person', 'a', ARRAY[n.nspowner], NULL, $call${1}$call$, true FROM ns n",
                people::caller(role),
                people::newcomer(role)
            ),
        )
    } else if read_only {
        ("", String::new())
    } else {
        (
            "('ledger','INSERT'), ",
            format!(
                "
                 UNION ALL
                 SELECT 'ledger', 'service_append', 'a', ARRAY[a.oid], NULL, $app${service}$app$, true
                 FROM app a"
            ),
        )
    };
    let (session_grants, session_policies) = if sessions {
        (
            "('sessions','SELECT'), ('sessions','INSERT'), ('sessions','DELETE'), ",
            format!(
                "
                 UNION ALL
                 SELECT 'sessions', 'service_open', 'a', ARRAY[a.oid], NULL, $app${service}$app$, true
                 FROM app a
                 UNION ALL
                 SELECT 'sessions', 'service_close', 'd', ARRAY[a.oid], $app${service}$app$, NULL, true
                 FROM app a"
            ),
        )
    } else {
        ("", String::new())
    };
    let mut checks = vec![
        compare(
            "Unexpected columns, types, defaults, nullability or column grants.",
            &format!("SELECT r.relname::text, a.attnum, a.attname::text,
                    format_type(a.atttypid, a.atttypmod), coalesce(c.collname::text, '')
             FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
             LEFT JOIN pg_collation c ON c.oid = a.attcollation
             WHERE r.relkind IN ({kinds}) AND a.attnum > 0 AND a.attnotnull
                 AND NOT (a.attisdropped OR a.atthasdef) AND a.attacl IS NULL
                 AND a.attidentity = '' AND a.attgenerated = ''
                 AND (c.oid IS NULL OR c.collnamespace = 'pg_catalog'::regnamespace)"),
            &format!("VALUES {}", columns.join(", ")),
        ),
        compare(
            "Unexpected ledger or contract constraints.",
            &format!("SELECT r.relname::text, k.conname::text, pg_get_constraintdef(k.oid)
             FROM relations r JOIN pg_constraint k ON k.conrelid = r.oid
             WHERE k.contype <> 'n'{fence}"),
            &format!("VALUES {}", constraints.join(", ")),
        ),
        compare(
            "Unexpected or invalid unique indexes.",
            "SELECT pg_get_indexdef(i.indexrelid)
             FROM relations r JOIN pg_index i ON i.indrelid = r.oid
             WHERE i.indisvalid AND i.indisready AND i.indislive AND i.indimmediate",
            &format!("VALUES {}", indexes.join(", ")),
        ),
        compare(
            "Unexpected schema or table grants, grant options or grantors.",
            "SELECT o.object, a.grantor, a.grantee, a.privilege_type, a.is_grantable
             FROM objects o CROSS JOIN LATERAL aclexplode(coalesce(o.acl, o.defaults)) a",
            &format!(
                "SELECT o.object, d.grantor, d.grantee, d.privilege_type, d.is_grantable
             FROM objects o CROSS JOIN LATERAL aclexplode(o.defaults) d
             UNION ALL
             SELECT g.object, n.nspowner, a.oid, g.priv, false
             FROM ns n, app a, (VALUES ('schema','USAGE'), ('ledger','SELECT'),
                                    {append_grant}{session_grants}('keys','SELECT'), ('contract','SELECT')) g(object,priv)"
            ),
        ),
        compare(
            "Unexpected row security policies, commands, roles or predicates.",
            "SELECT r.relname::text, p.polname::text, p.polcmd::text, p.polroles,
                    pg_get_expr(p.polqual,p.polrelid), pg_get_expr(p.polwithcheck,p.polrelid),
                    p.polpermissive
             FROM relations r JOIN pg_policy p ON p.polrelid = r.oid",
            &format!(
                "SELECT t, 'deployment', '*', ARRAY[n.nspowner], $owner${OWNER}$owner$, $owner${OWNER}$owner$, true
                 FROM ns n, (VALUES {all_tables}) tables(t)
                 UNION ALL
                 SELECT t, 'service_read', 'r', ARRAY[a.oid], $app${service}$app$, NULL, true
                 FROM app a, (VALUES {read_tables}) tables(t){append_policy}{session_policies}"
            ),
        ),
    ];
    if rows {
        checks.extend(functions(schema));
        checks.push(PARTS.into());
    }
    // In the other mode the namespace has no function at all.
    let (routine, definer) = if rows {
        ("false", " AND p.pronamespace <> (SELECT oid FROM ns)")
    } else {
        (
            "EXISTS (SELECT FROM ns n JOIN pg_proc p ON p.pronamespace = n.oid)",
            "",
        )
    };
    let (sequence, objects) = if rows {
        (
            "CASE relkind WHEN 'S' THEN 's'::\"char\" ELSE 'r'::\"char\" END",
            "'r','p','S'",
        )
    } else {
        ("'r'", "'r'")
    };
    let relations = format!("('{}')", {
        let mut all: Vec<_> = tables.iter().map(|(name, _)| *name).collect();
        all.extend(rows.then_some(people::SEQUENCE));
        all.join("','")
    });
    let checks = checks.join("\nUNION ALL\n");
    format!(
        "WITH ns AS (
            SELECT oid, nspowner, nspacl FROM pg_namespace WHERE nspname = '{schema}'
        ), app AS (
            SELECT * FROM pg_roles WHERE rolname = '{role}'
        ), relations AS (
            SELECT c.* FROM pg_class c JOIN ns n ON c.relnamespace = n.oid{whole}
        ), objects AS (
            SELECT 'schema'::text AS object, nspacl AS acl, acldefault('n', nspowner) AS defaults FROM ns
            UNION ALL
            SELECT relname::text, relacl, acldefault({sequence}, relowner) FROM relations WHERE relkind IN ({objects})
        )
        SELECT 'Missing private PostgreSQL schema.' WHERE NOT EXISTS (SELECT FROM ns)
        UNION ALL
        SELECT 'Use the dedicated service login or its separate deployment owner.'
        WHERE current_user <> session_user OR NOT EXISTS (
            SELECT FROM ns n, app a
            WHERE a.oid <> n.nspowner
                AND current_user IN (a.rolname, pg_get_userbyid(n.nspowner))
        )
        UNION ALL
        SELECT 'A dedicated, restricted PostgreSQL login without role memberships is required.'
        WHERE NOT EXISTS (
            SELECT FROM app a
            WHERE a.rolcanlogin AND NOT (a.rolsuper OR a.rolbypassrls OR a.rolcreatedb
                OR a.rolcreaterole OR a.rolreplication)
                AND has_database_privilege(a.oid, current_database(), 'CONNECT')
                AND NOT has_database_privilege(a.oid, current_database(), 'CREATE')
                AND NOT EXISTS (SELECT FROM pg_database WHERE datdba = a.oid)
                AND NOT EXISTS (SELECT FROM pg_auth_members WHERE a.oid IN (member, roleid))
        )
        UNION ALL
        SELECT 'Service role has schema creation rights, owns objects or can access another ledger.'
        WHERE EXISTS (
            SELECT FROM app a, pg_namespace s
            WHERE s.nspname !~ '^pg_(toast_)?temp_' AND (
                s.nspowner = a.oid OR has_schema_privilege(a.oid, s.oid, 'CREATE')
                OR (s.nspname ~ '^aiv_tx_' AND s.nspname <> '{schema}'
                    AND has_schema_privilege(a.oid, s.oid, 'USAGE'))
            )
        )
        UNION ALL
        SELECT 'Service role owns or has privileges on other user tables or sequences.'
        WHERE EXISTS (
            SELECT FROM app a, pg_class c JOIN pg_namespace s ON s.oid = c.relnamespace
            WHERE c.relpersistence <> 't'
              AND s.nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast', '{schema}')
              AND (
                c.relowner = a.oid
                OR (c.relkind IN ('r','p','v','m','f')
                    AND (has_table_privilege(a.oid, c.oid, 'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER,MAINTAIN')
                        OR has_any_column_privilege(a.oid, c.oid, 'SELECT,INSERT,UPDATE,REFERENCES')))
                OR (c.relkind = 'S' AND has_sequence_privilege(a.oid, c.oid, 'SELECT,UPDATE,USAGE'))
            )
        )
        UNION ALL
        SELECT 'Service role owns user routines or can execute a SECURITY DEFINER routine.'
        WHERE EXISTS (
            SELECT FROM app a, pg_proc p JOIN pg_namespace s ON s.oid = p.pronamespace
            WHERE s.nspname NOT IN ('pg_catalog', 'information_schema')
                AND s.nspname !~ '^pg_(toast_)?temp_'
                AND (p.proowner = a.oid OR (p.prosecdef{definer}
                    AND has_schema_privilege(a.oid, s.oid, 'USAGE')
                    AND has_function_privilege(a.oid, p.oid, 'EXECUTE')))
        )
        UNION ALL
        SELECT 'Unexpected objects, owner, persistence or row security settings.'
        WHERE (SELECT count(*) FROM relations) <> {relation_count} OR EXISTS (
            SELECT FROM relations r, ns n
            WHERE r.relowner <> n.nspowner OR r.relpersistence <> 'p'
                OR r.relkind NOT IN ('i',{objects})
                OR (r.relkind <> 'i' AND r.relname NOT IN {relations})
                OR (r.relkind IN ({kinds}) AND NOT (r.relrowsecurity AND r.relforcerowsecurity))
                OR (r.relkind = 'r' AND (r.relam <> (SELECT oid FROM pg_am WHERE amname = 'heap')))
        )
        UNION ALL
        SELECT 'Unexpected functions, triggers, rules, inheritance, columns or invalid constraints.'
        WHERE {routine}
           OR EXISTS (SELECT FROM relations r JOIN pg_trigger t ON t.tgrelid = r.oid)
           OR EXISTS (SELECT FROM relations r JOIN pg_rewrite w ON w.ev_class = r.oid)
           OR EXISTS (SELECT FROM relations r JOIN pg_inherits i ON r.oid IN (i.inhparent,i.inhrelid){inherits})
           OR EXISTS (SELECT FROM relations r JOIN pg_constraint k ON k.conrelid = r.oid
                     WHERE NOT k.convalidated OR (to_jsonb(k)->>'conenforced') = 'false')
           OR EXISTS (SELECT FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
                     WHERE a.attnum < 0 AND a.attacl IS NOT NULL)
           OR (SELECT count(*) FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
               WHERE r.relkind IN ({kinds}) AND a.attnum > 0) <> {column_count}
        UNION ALL
        {checks}"
    )
}

/// A partition holds rows of the history and nothing that could run or open them.
const PARTS: &str = "SELECT 'Unexpected partition of the grant history.' WHERE EXISTS (
    SELECT FROM ns n JOIN pg_class c ON c.relnamespace = n.oid
    WHERE c.relispartition AND (c.relkind <> 'r' OR c.relowner <> n.nspowner OR c.relpersistence <> 'p'
        OR c.relname !~ '^grant_history_([0-9]{4}_[0-9]{2}|default)$'
        OR EXISTS (SELECT FROM aclexplode(c.relacl) a WHERE a.grantee <> n.nspowner)
        OR EXISTS (SELECT FROM pg_attribute a WHERE a.attrelid = c.oid AND a.attacl IS NOT NULL)
        OR EXISTS (SELECT FROM pg_trigger t WHERE t.tgrelid = c.oid)
        OR EXISTS (SELECT FROM pg_rewrite w WHERE w.ev_class = c.oid)
        OR EXISTS (SELECT FROM pg_policy p WHERE p.polrelid = c.oid)
        OR NOT EXISTS (SELECT FROM pg_inherits i JOIN pg_class h ON h.oid = i.inhparent
            WHERE i.inhrelid = c.oid AND h.relnamespace = n.oid AND h.relname = 'grant_history'))
)";

/// The functions run with the rights of the deployment login. So the audit compares
/// each one whole, with its text, its settings and who may call it.
fn functions(schema: &str) -> [String; 2] {
    let all = people::functions(schema);
    let settings = people::SETTINGS.map(|(name, value)| format!("{name}={value}"));
    let settings = settings.join(";");
    let texts: Vec<_> = all
        .iter()
        .map(|f| {
            format!(
                "('{}', '{}', '{}', '{}', '{settings}', $body${}$body$)",
                f.name, f.arguments, f.result, f.language, f.body
            )
        })
        .collect();
    let names: Vec<_> = all.iter().map(|f| format!("('{}')", f.name)).collect();
    [
        compare(
            "Unexpected text, arguments, settings or owner of a function.",
            "SELECT p.proname::text, pg_get_function_identity_arguments(p.oid),
                    pg_get_function_result(p.oid), l.lanname::text,
                    array_to_string(p.proconfig, ';'), p.prosrc
             FROM ns n JOIN pg_proc p ON p.pronamespace = n.oid JOIN pg_language l ON l.oid = p.prolang
             WHERE p.prosecdef AND p.proowner = n.nspowner AND p.prokind = 'f'
                 AND p.provolatile = 'v' AND NOT p.proisstrict
             UNION ALL
             SELECT p.proname::text, NULL, NULL, NULL, NULL, NULL
             FROM ns n JOIN pg_proc p ON p.pronamespace = n.oid
             WHERE NOT p.prosecdef OR p.proowner <> n.nspowner OR p.prokind <> 'f'
                 OR p.provolatile <> 'v' OR p.proisstrict",
            &format!("VALUES {}", texts.join(", ")),
        ),
        compare(
            "Unexpected right to call a function.",
            "SELECT p.proname::text, a.grantee, a.privilege_type, a.is_grantable
             FROM ns n JOIN pg_proc p ON p.pronamespace = n.oid
             CROSS JOIN LATERAL aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a",
            &format!(
                "SELECT f.name, r.oid, 'EXECUTE', false FROM (VALUES {}) f(name),
                    (SELECT nspowner FROM ns UNION ALL SELECT oid FROM app) r(oid)",
                names.join(", ")
            ),
        ),
    ]
}
