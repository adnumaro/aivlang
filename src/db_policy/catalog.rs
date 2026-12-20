//! One read-only query shared by deployment, live audit and v1 import.
//! Return only fixed findings. Database object names and definitions may
//! themselves contain untrusted or private data.
use super::{KEYS, OWNER, TABLES, service};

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
) -> String {
    let mut columns = vec![];
    let mut constraints = vec![];
    let mut indexes = vec![];
    for &(table, fields) in TABLES {
        for (i, (column, ty, check)) in fields
            .iter()
            .copied()
            .chain(super::projections(projected && table == "ledger"))
            .chain(super::grants(guarded && table == "contract"))
            .enumerate()
        {
            let collation = if ty == "text" { "C" } else { "" };
            columns.push(format!(
                "('{table}', {}, '{column}', '{ty}', '{collation}')",
                i + 1
            ));
            constraints.push(format!(
                "('{table}', '{table}_{column}_check', $$CHECK ({check})$$)"
            ));
        }
    }
    for &(table, name, key) in KEYS {
        constraints.push(format!("('{table}', '{name}', '{key}')"));
        let (_, fields) = key.split_once('(').unwrap();
        indexes.push(format!(
            "('CREATE UNIQUE INDEX {name} ON {schema}.{table} USING btree ({fields}')"
        ));
    }

    let column_count = columns.len();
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
    let (append_grant, append_policy) = if read_only {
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
    let checks = [
        compare(
            "Unexpected columns, types, defaults, nullability or column grants.",
            "SELECT r.relname::text, a.attnum, a.attname::text,
                    format_type(a.atttypid, a.atttypmod), coalesce(c.collname::text, '')
             FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
             LEFT JOIN pg_collation c ON c.oid = a.attcollation
             WHERE r.relkind = 'r' AND a.attnum > 0 AND a.attnotnull
                 AND NOT (a.attisdropped OR a.atthasdef) AND a.attacl IS NULL
                 AND a.attidentity = '' AND a.attgenerated = ''
                 AND (c.oid IS NULL OR c.collnamespace = 'pg_catalog'::regnamespace)",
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
                                    {append_grant}('contract','SELECT')) g(object,priv)"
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
                 FROM ns n, (VALUES ('contract'), ('ledger')) tables(t)
                 UNION ALL
                 SELECT t, 'service_read', 'r', ARRAY[a.oid], $app${service}$app$, NULL, true
                 FROM app a, (VALUES ('contract'), ('ledger')) tables(t){append_policy}"
            ),
        ),
    ];
    let checks = checks.join("\nUNION ALL\n");
    format!(
        "WITH ns AS (
            SELECT oid, nspowner, nspacl FROM pg_namespace WHERE nspname = '{schema}'
        ), app AS (
            SELECT * FROM pg_roles WHERE rolname = '{role}'
        ), relations AS (
            SELECT c.* FROM pg_class c JOIN ns n ON c.relnamespace = n.oid
        ), objects AS (
            SELECT 'schema'::text AS object, nspacl AS acl, acldefault('n', nspowner) AS defaults FROM ns
            UNION ALL
            SELECT relname::text, relacl, acldefault('r', relowner) FROM relations WHERE relkind = 'r'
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
                AND (p.proowner = a.oid OR (p.prosecdef
                    AND has_schema_privilege(a.oid, s.oid, 'USAGE')
                    AND has_function_privilege(a.oid, p.oid, 'EXECUTE')))
        )
        UNION ALL
        SELECT 'Unexpected objects, owner, persistence or row security settings.'
        WHERE (SELECT count(*) FROM relations) <> 5 OR EXISTS (
            SELECT FROM relations r, ns n
            WHERE r.relowner <> n.nspowner OR r.relpersistence <> 'p'
                OR r.relkind NOT IN ('r','i')
                OR (r.relkind = 'r' AND (r.relname NOT IN ('contract','ledger')
                    OR NOT (r.relrowsecurity AND r.relforcerowsecurity)
                    OR r.relam <> (SELECT oid FROM pg_am WHERE amname = 'heap')))
        )
        UNION ALL
        SELECT 'Unexpected functions, triggers, rules, inheritance, columns or invalid constraints.'
        WHERE EXISTS (SELECT FROM ns n JOIN pg_proc p ON p.pronamespace = n.oid)
           OR EXISTS (SELECT FROM relations r JOIN pg_trigger t ON t.tgrelid = r.oid)
           OR EXISTS (SELECT FROM relations r JOIN pg_rewrite w ON w.ev_class = r.oid)
           OR EXISTS (SELECT FROM relations r JOIN pg_inherits i ON r.oid IN (i.inhparent,i.inhrelid))
           OR EXISTS (SELECT FROM relations r JOIN pg_constraint k ON k.conrelid = r.oid
                     WHERE NOT k.convalidated OR (to_jsonb(k)->>'conenforced') = 'false')
           OR EXISTS (SELECT FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
                     WHERE a.attnum < 0 AND a.attacl IS NOT NULL)
           OR (SELECT count(*) FROM relations r JOIN pg_attribute a ON r.oid = a.attrelid
               WHERE r.relkind = 'r' AND a.attnum > 0) <> {column_count}
        UNION ALL
        {checks}"
    )
}
