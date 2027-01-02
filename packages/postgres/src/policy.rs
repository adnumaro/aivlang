//! Each sealed ledger occupies one private PostgreSQL schema. Readers can
//! select frames. Transaction services can also append them. Only the deployer
//! can rewrite history during rotation. No key material belongs in the DDL.
mod catalog;
mod issuer;
mod people;

use postgres::{Client, GenericClient, IsolationLevel, Transaction};

/// Bump this number when the Kit changes the layout of a PostgreSQL transaction
/// namespace. Update the constraint and review the DDL digests below in the same
/// change. Application record types and revisions have their own checks.
pub const STORAGE_FORMAT: i32 = 1;
// The activation helper cannot lock the contract a second time. Its caller
// checks both this constraint and the row before starting the helper.
pub(crate) const FORMAT_CHECK: &str = "contract_storage_format_1_check";

#[derive(Clone, Copy)]
pub struct Plan<'a> {
    pub namespace: &'a str,
    pub role: &'a str,
    pub read_only: bool,
    pub projected: bool,
    pub guarded: bool,
    /// People and their grants are rows of this namespace, and no file of the operator.
    pub people: bool,
    /// People sign in to the pages of this service with a browser.
    pub sessions: bool,
    pub shape: &'a str,
    pub proof: &'a str,
}

/// The keys of the service, wrapped with the root key. Only its host can open them. `mark` says
/// which root it was.
pub struct Wrapped {
    pub mark: Vec<u8>,
    pub sealed: Vec<u8>,
}

fn checked_schema(namespace: &str, role: &str) -> Result<String, String> {
    let valid = |s: &str| {
        s.len() <= 41
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    };
    if !valid(namespace) || !valid(role) || role.starts_with("pg_") {
        return Err("Invalid PostgreSQL namespace or service role.".into());
    }
    Ok(format!("aiv_tx_{namespace}"))
}

pub fn guard(
    namespace: &str,
    role: &str,
    read_only: bool,
    projected: bool,
    guarded: bool,
    people: bool,
    sessions: bool,
) -> Result<String, String> {
    let schema = checked_schema(namespace, role)?;
    let fits = |sessions| {
        let issues = catalog::issues(&schema, role, read_only, projected, guarded, people, sessions);
        format!("NOT EXISTS ({issues})")
    };
    // The namespace keeps its sessions when a later version has no pages.
    Ok(match sessions || !guarded {
        true => format!("SELECT {}", fits(sessions)),
        false => format!("SELECT {} OR {}", fits(false), fits(true)),
    })
}

impl Plan<'_> {
    fn schema(&self) -> Result<String, String> {
        checked_schema(self.namespace, self.role)
    }

    fn contract(&self) -> [&(dyn postgres::types::ToSql + Sync); 2] {
        [&self.shape, &self.proof]
    }
}

// Each check uses PostgreSQL's canonical spelling so it can also be compared
// with pg_get_expr. Never take a catalog fingerprint from the installed DB.
type Column = (&'static str, &'static str, &'static str);
const CONTRACT: &[Column] = &[
    ("singleton", "boolean", "singleton"),
    ("storage_format", "integer", "(storage_format = 1)"),
    (
        "shape",
        "text",
        "((shape = 'raw'::text) OR (shape ~ '^[0-9a-f]{64}$'::text))",
    ),
    ("proof", "text", "(proof ~ '^[0-9a-f]{64}$'::text)"),
];
/// The random keys that seal everything else, wrapped with the root key that the operator keeps.
/// The service reads its row when it starts and never writes it. `holder` says whose keys they
/// are: a byte for the sort of holder and 16 that say which one. 1 is the service, 2 a person, and 3
/// a record that stands for a person. Only the row of the service has a mark, because a key of the
/// service seals the others. Every row has the same size, so none says how long a name is.
const KEPT: &str = "keys";
const KEY: &[Column] = &[
    ("holder", "bytea", "(octet_length(holder) = 17)"),
    (
        "mark",
        "bytea",
        "((octet_length(mark) = 0) OR (octet_length(mark) = 8))",
    ),
    (
        "sealed",
        "bytea",
        "((octet_length(sealed) >= 297) AND (octet_length(sealed) <= 1065))",
    ),
];
/// The holder of the row that every namespace has.
const SERVICE: &[u8] = &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// The host seals what stands in these tables, and rounds every length up (packages/server/seal.hrl).
/// A frame has a head and a part of 104 bytes at least. It has room for a command of 1 MiB, rounded
/// up, and for more than one part.
const LEDGER: &[Column] = &[
    ("request_id", "bytea", "(octet_length(request_id) = 32)"),
    ("entity_key", "bytea", "(octet_length(entity_key) = 32)"),
    ("revision", "bigint", "(revision > 0)"),
    (
        "frame",
        "bytea",
        "((octet_length(frame) >= 212) AND (octet_length(frame) <= 1310720))",
    ),
];
const VISIBLE: Column = ("visible", "text", "(octet_length(visible) <= 1048576)");
fn projections(projected: bool) -> impl Iterator<Item = Column> {
    projected.then_some(VISIBLE).into_iter()
}
const GRANTS: &[Column] = &[
    ("grant_epoch", "bigint", "(grant_epoch >= 0)"),
    (
        "grant_digest",
        "text",
        "((grant_digest = ''::text) OR (grant_digest ~ '^[0-9a-f]{64}$'::text))",
    ),
];
fn grants(guarded: bool) -> impl Iterator<Item = Column> {
    GRANTS.iter().copied().filter(move |_| guarded)
}
const TABLES: &[(&str, &[Column])] = &[("contract", CONTRACT), (KEPT, KEY), ("ledger", LEDGER)];
/// The browsers that have signed in. The service keeps the SHA-256 of what a cookie holds, and
/// seals whose session it is. It can add and delete a row, and never change one.
const SESSIONS: &str = "sessions";
const SESSION: &[Column] = &[
    ("id", "bytea", "(octet_length(id) = 32)"),
    ("ends", "timestamp with time zone", "(ends IS NOT NULL)"),
    (
        "sealed",
        "bytea",
        "((octet_length(sealed) >= 105) AND (octet_length(sealed) <= 1065))",
    ),
];
fn session_index(schema: &str) -> String {
    format!("CREATE INDEX sessions_ends ON {schema}.{SESSIONS} USING btree (ends)")
}
/// What each number of the contract stood for, and when. The host seals it
/// (packages/server/maintenance.hrl). Only an operator reads it or adds a row, in the transaction
/// that makes the activation, and nothing deletes one.
const ACTIVATIONS: &str = "activations";
const ACTIVATION: &[Column] = &[
    ("epoch", "bigint", "(epoch > 0)"),
    ("at", "timestamp with time zone", "(at IS NOT NULL)"),
    (
        "sealed",
        "bytea",
        "((octet_length(sealed) >= 105) AND (octet_length(sealed) <= 1310720))",
    ),
];
/// The tables of a namespace, each with its columns in order.
fn tables(
    projected: bool,
    guarded: bool,
    people: bool,
    sessions: bool,
) -> impl Iterator<Item = (&'static str, Vec<Column>)> {
    let rows = people.then_some(people::TABLES).into_iter().flatten();
    let past = guarded.then_some(&(ACTIVATIONS, ACTIVATION));
    let own = sessions.then_some(&(SESSIONS, SESSION));
    TABLES.iter().chain(rows).chain(past).chain(own).map(move |&(table, columns)| {
        let mut columns = columns.to_vec();
        match table {
            "ledger" => columns.extend(projections(projected)),
            KEPT => columns.extend(people.then_some(people::NAME)),
            "contract" => {
                columns.extend(grants(guarded));
                columns.extend(people.then_some(people::CONTRACT).into_iter().flatten());
            }
            _ => {}
        }
        (table, columns)
    })
}
type Key = (&'static str, &'static str, &'static str);
fn keys(people: bool, guarded: bool, sessions: bool) -> impl Iterator<Item = &'static Key> {
    const PAST: &Key = &(ACTIVATIONS, "activations_pkey", "PRIMARY KEY (epoch)");
    const OWN: &Key = &(SESSIONS, "sessions_pkey", "PRIMARY KEY (id)");
    KEYS.iter()
        .chain(people.then_some(people::KEYS).into_iter().flatten())
        .chain(guarded.then_some(PAST))
        .chain(sessions.then_some(OWN))
}
fn readable(table: &str) -> bool {
    matches!(table, "contract" | KEPT | "ledger" | SESSIONS) || people::READ.contains(&table)
}
/// Where the functions of the service read and write. To the keys they only add somebody, and to
/// what operators have activated they have no way.
fn called(table: &str) -> bool {
    !matches!(table, KEPT | ACTIVATIONS)
}
const KEYS: &[Key] = &[
    ("contract", "contract_pkey", "PRIMARY KEY (singleton)"),
    (KEPT, "keys_pkey", "PRIMARY KEY (holder)"),
    ("ledger", "ledger_pkey", "PRIMARY KEY (request_id)"),
    (
        "ledger",
        "ledger_entity_key_revision_key",
        "UNIQUE (entity_key, revision)",
    ),
];
const OWNER: &str = "(CURRENT_USER = SESSION_USER)";
fn service(role: &str) -> String {
    format!("({OWNER} AND (CURRENT_USER = '{role}'::name))")
}

const SETUP: &[&str] = &[
    "SET LOCAL search_path = pg_catalog, pg_temp",
    "SET LOCAL row_security = on",
    "SET LOCAL quote_all_identifiers = off",
    "SET LOCAL lock_timeout = '5s'",
];

fn ddl(
    schema: &str,
    role: &str,
    read_only: bool,
    projected: bool,
    guarded: bool,
    people: bool,
    sessions: bool,
) -> Vec<String> {
    let mut statements = vec![
        format!("CREATE SCHEMA {schema}"),
        format!("REVOKE ALL ON SCHEMA {schema} FROM PUBLIC"),
        format!(r#"GRANT USAGE ON SCHEMA {schema} TO "{role}""#),
    ];
    let all = tables(projected, guarded, people, sessions);
    statements.extend(all.flat_map(|(table, columns)| create(schema, role, people, table, &columns)));
    if people {
        statements.extend(people::ddl(schema, role));
    } else if !read_only {
        let allowed = service(role);
        statements.extend([
            format!(r#"CREATE POLICY service_append ON {schema}.ledger FOR INSERT TO "{role}" WITH CHECK {allowed}"#),
            format!(r#"GRANT INSERT ON TABLE {schema}.ledger TO "{role}""#),
        ]);
    }
    statements
}

/// Hash exactly the SQL that deploy_with_issuer sends for a new transaction
/// namespace. Even a change in whitespace calls for review. A change to the
/// spelling alone can keep the number if the installed layout stays the same.
#[test]
fn storage_format_matches_the_deployed_ddl() {
    const FORMAT: i32 = 1;
    // Only a directory can expose a projection. Both a directory and people
    // stored in rows can have browser sessions.
    let layouts = [
        // Name, [read_only, projected, guarded, people, sessions], SHA-256
        ("private", [true, false, false, false, false], "ed01dd07f83df7b0288927d524723c81fa9e863ff36940915ee053ee9f7eb8bb"),
        ("transaction", [false, false, false, false, false], "8d06b41598f3b6cba5df506166bfbaa997dc89a7f72e9c8d4a07b22d95c19825"),
        ("directory", [false, false, true, false, false], "85071f8afd284d5239de06f10702b972960307694ae7dffff3734417aff832d3"),
        ("directory with sessions", [false, false, true, false, true], "6b6c65b7129f71ef1d677572a476f8342bd77752ecd399fb5a24a45381ee0d69"),
        ("projected directory", [false, true, true, false, false], "da288cd8be38eab3399d6d0528e810c6df4d97d581c42ad508e098bbc6a507bb"),
        ("projected directory with sessions", [false, true, true, false, true], "26a0ccbbbee332c5cebd1712132d4bf6e8a0a3f2b601097c59696a1503db88e0"),
        ("people in rows", [false, false, true, true, false], "48de7219b2d8203df62f1e9be274e2f10a3e6824c280b02660fc41c7d71988c0"),
        ("people in rows with sessions", [false, false, true, true, true], "85b48f7c8ec1c0fbd9e0bd159665ec8cc0b69157bac3ded35fe21c88c8fa6c8f"),
    ];
    let declaration = format!(
        "storage_format integer NOT NULL CONSTRAINT contract_storage_format_{STORAGE_FORMAT}_check CHECK ((storage_format = {STORAGE_FORMAT}))"
    );
    let mut changed = Vec::new();
    for (name, [read_only, projected, guarded, people, sessions], expected) in layouts {
        let sql = ddl("aiv_tx_sample", "sample_service", read_only, projected, guarded, people, sessions).join("; ");
        assert!(sql.contains(&declaration), "{name} must declare storage format {STORAGE_FORMAT}");
        let digest = crate::hash(&sql);
        if digest != expected {
            changed.push(format!("{name} = {digest}"));
        }
    }
    assert!(
        STORAGE_FORMAT == FORMAT && changed.is_empty(),
        "Reviewed storage format {FORMAT}, current format {STORAGE_FORMAT}. Review changes to the deployed DDL.\n{}",
        changed.join("\n")
    );
}

/// One table with everything that belongs to it alone.
fn create(schema: &str, role: &str, people: bool, table: &str, columns: &[Column]) -> Vec<String> {
    let mut statements = Vec::new();
    let allowed = service(role);
    let name = format!("{schema}.{table}");
    let fields = columns.iter().map(|&(column, ty, check)| {
        let collation = if ty == "text" { r#" COLLATE "C""# } else { "" };
        if column == "storage_format" {
            return format!("{column} {ty} NOT NULL CONSTRAINT {FORMAT_CHECK} CHECK ({check})");
        }
        format!("{column} {ty}{collation} NOT NULL CHECK ({check})")
    });
    let keys = keys(people, true, true)
        .filter(|k| k.0 == table)
        .map(|&(_, key, def)| format!("CONSTRAINT {key} {def}"));
    let fields = fields.chain(keys).collect::<Vec<_>>().join(",\n    ");
    statements.extend([
        format!(
            "CREATE TABLE {name} (\n    {fields}\n){}",
            if table == people::HISTORY { " PARTITION BY RANGE (at)" } else { "" }
        ),
        format!("REVOKE ALL ON TABLE {name} FROM PUBLIC"),
        format!("ALTER TABLE {name} ENABLE ROW LEVEL SECURITY"),
        format!("ALTER TABLE {name} FORCE ROW LEVEL SECURITY"),
        format!("CREATE POLICY deployment ON {name} FOR ALL TO CURRENT_USER USING {OWNER} WITH CHECK {OWNER}"),
    ]);
    if readable(table) {
        statements.extend([
            format!(
                r#"CREATE POLICY service_read ON {name} FOR SELECT TO "{role}" USING {allowed}"#
            ),
            format!(r#"GRANT SELECT ON TABLE {name} TO "{role}""#),
        ]);
    }
    if people {
        let caller = people::caller(role);
        statements.extend(match table {
            KEPT => vec![
                // ANALYZE would copy rows into the catalog, and the old row of somebody who is erased opens what
                // was about them. It has to be so before the first one, because nothing takes them out again.
                format!("ALTER TABLE {name} ALTER COLUMN sealed SET STATISTICS 0, ALTER COLUMN name SET STATISTICS 0"),
                format!("CREATE POLICY service_function ON {name} FOR SELECT TO CURRENT_USER USING {caller}"),
                format!("CREATE POLICY service_person ON {name} FOR INSERT TO CURRENT_USER WITH CHECK {}", people::newcomer(role)),
            ],
            _ if called(table) => vec![format!("CREATE POLICY service_function ON {name} FOR ALL TO CURRENT_USER USING {caller} WITH CHECK {caller}")],
            _ => vec![],
        });
    }
    if table == SESSIONS {
        statements.extend([
            session_index(schema),
            format!(r#"CREATE POLICY service_open ON {name} FOR INSERT TO "{role}" WITH CHECK {allowed}"#),
            format!(r#"CREATE POLICY service_close ON {name} FOR DELETE TO "{role}" USING {allowed}"#),
            format!(r#"GRANT INSERT, DELETE ON TABLE {name} TO "{role}""#),
        ]);
    }
    statements
}

fn insert(schema: &str, guarded: bool, people: bool) -> String {
    let (columns, values) = if people {
        (
            ", grant_epoch, grant_digest, people",
            ", 0, '', 'rows'",
        )
    } else if guarded {
        (", grant_epoch, grant_digest", ", 0, ''")
    } else {
        ("", "")
    };
    format!(
        "INSERT INTO {schema}.contract (singleton, storage_format, shape, proof{columns}) VALUES (true, {STORAGE_FORMAT}, $1, $2{values})"
    )
}

fn hold(schema: &str, people: bool) -> String {
    let (column, value) = if people { (", name", ", ''") } else { ("", "") };
    format!("INSERT INTO {schema}.{KEPT} (holder, mark, sealed{column}) VALUES ($1, $2, $3{value})")
}

/// Review text only. The key confirmation is always bound separately.
pub fn sql(plan: &Plan<'_>) -> Result<String, String> {
    let schema = plan.schema()?;
    let setup = SETUP.join(";\n");
    let create = ddl(
        &schema,
        plan.role,
        plan.read_only,
        plan.projected,
        plan.guarded,
        plan.people,
        plan.sessions,
    )
    .join(";\n");
    let bind = insert(&schema, plan.guarded, plan.people);
    let hold = hold(&schema, plan.people);
    Ok(format!(
        "-- Review only. Deploy checks the live catalog before commit.\n\
         BEGIN;\n{setup};\n{create};\n\
         -- Bound parameters are shape and key confirmation.\n\
         {bind};\n\
         -- Bound parameters are the service, the mark of the root key and the wrapped keys.\n\
         {hold};\nCOMMIT;\n"
    ))
}

/// Repartition owns the transaction and locks. The Aiv driver prepares
/// each statement separately and checks the result of the last but two. Then it binds
/// the contract and the wrapped keys as a new deployment does.
pub fn create_sql(plan: &Plan<'_>) -> Result<Vec<String>, String> {
    let schema = plan.schema()?;
    let mut statements: Vec<_> = SETUP.iter().map(|s| s.to_string()).collect();
    statements.extend(ddl(
        &schema,
        plan.role,
        plan.read_only,
        plan.projected,
        plan.guarded,
        plan.people,
        plan.sessions,
    ));
    statements.push(guard(
        plan.namespace,
        plan.role,
        plan.read_only,
        plan.projected,
        plan.guarded,
        plan.people,
        plan.sessions,
    )?);
    statements.push(insert(&schema, plan.guarded, plan.people));
    statements.push(hold(&schema, plan.people));
    Ok(statements)
}

// Never interpolate the driver's message, detail, row data or URL.
fn failure(e: postgres::Error) -> String {
    match e.code() {
        Some(code) => format!(
            "PostgreSQL policy check or deployment failed (SQLSTATE {}).",
            code.code()
        ),
        None => "PostgreSQL policy check or deployment could not complete.".into(),
    }
}

fn configure(tx: &mut Transaction<'_>) -> Result<(), String> {
    tx.batch_execute(&SETUP.join("; ")).map_err(failure)
}

/// Read the declaration alone. Do not select from a relation whose policies,
/// columns and ownership have not yet passed the full audit.
pub fn declared_format(db: &mut Client, namespace: &str, role: &str) -> Result<Option<i32>, String> {
    let schema = checked_schema(namespace, role)?;
    let mut tx = db.build_transaction().read_only(true).start().map_err(failure)?;
    configure(&mut tx)?;
    let number = format_declaration(&mut tx, &schema)?;
    tx.commit().map_err(failure)?;
    Ok(number)
}

/// Also used by a generated host to explain a rejected catalog. No row of
/// the contract itself can be trusted yet. Two matches already mean ambiguity.
pub const FORMAT_DECLARATION: &str = "SELECT a.attnum, pg_get_expr(k.conbin, k.conrelid)
    FROM pg_namespace n JOIN pg_class c ON c.relnamespace=n.oid
    LEFT JOIN pg_attribute a ON a.attrelid=c.oid AND a.attname='storage_format'
        AND a.attnum>0 AND NOT a.attisdropped
    LEFT JOIN pg_constraint k ON k.conrelid=c.oid AND k.contype='c'
        AND k.convalidated AND k.conkey=ARRAY[a.attnum]
        AND a.atttypid='integer'::regtype AND a.attnotnull AND a.attgenerated=''
    WHERE n.nspname=$1 AND c.relname='contract' AND c.relkind='r' LIMIT 2";

fn format_declaration(tx: &mut Transaction<'_>, schema: &str) -> Result<Option<i32>, String> {
    let rows = tx.query(FORMAT_DECLARATION, &[&schema]).map_err(failure)?;
    let invalid = "Missing contract table or ambiguous storage format declaration.";
    let [row] = rows.as_slice() else { return Err(invalid.into()) };
    if row.get::<_, Option<i16>>(0).is_none() {
        return Ok(None);
    }
    row.get::<_, Option<&str>>(1)
        .and_then(|check| check.strip_prefix("(storage_format = ")?.strip_suffix(')')?.parse().ok())
        .map(Some)
        .ok_or_else(|| invalid.into())
}

fn require_format(tx: &mut Transaction<'_>, schema: &str) -> Result<(), String> {
    match format_declaration(tx, schema)? {
        Some(STORAGE_FORMAT) => Ok(()),
        found => {
            let label = found.map_or_else(|| "unnumbered".to_owned(), |n| n.to_string());
            Err(format!("Unsupported storage format ({label}). This Kit requires format {STORAGE_FORMAT}. Use a new namespace. There is no automatic conversion."))
        }
    }
}

/// Only whether something has the name of the table. The audit says whether it is the table.
fn has(tx: &mut Transaction<'_>, schema: &str, table: &str) -> Result<bool, String> {
    tx.query_one(
        "SELECT EXISTS (SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = $1 AND c.relname = $2)",
        &[&schema, &table],
    )
    .map(|row| row.get(0))
    .map_err(failure)
}

/// What the tables are, without a look at what is in them.
fn drift(tx: &mut Transaction<'_>, plan: &Plan<'_>, schema: &str) -> Result<Vec<String>, String> {
    if let Err(why) = require_format(tx, schema) {
        return Ok(vec![why]);
    }
    if plan.sessions && !has(tx, schema, SESSIONS)? {
        return Ok(vec!["This service has pages now, and its namespace has no table for their sessions. Run aivk deploy once more, which adds it.".into()]);
    }
    installed(tx, plan, schema)
}

/// The same for a namespace that can still lack a table which the next deployment adds.
fn installed(tx: &mut Transaction<'_>, plan: &Plan<'_>, schema: &str) -> Result<Vec<String>, String> {
    // The namespace keeps its sessions when a later version has no pages.
    let sessions = plan.guarded && has(tx, schema, SESSIONS)?;
    let query = catalog::issues(
        schema,
        plan.role,
        plan.read_only,
        plan.projected,
        plan.guarded,
        plan.people,
        sessions,
    );
    let rows = tx.query(&query, &[]).map_err(failure)?;
    Ok(rows.into_iter().map(|row| row.get(0)).collect())
}

/// The keys of a namespace as they are stored, for its host to open. Nothing if there is no
/// namespace or if its tables are not the ones of the Kit. What is wrong then, the next step says.
pub fn wrapped(db: &mut Client, plan: &Plan<'_>) -> Result<Option<Wrapped>, String> {
    Ok(kept(db, plan, "holder", SERVICE)?.map(|row| row.keys))
}

/// Somebody who is there, by the keyed digest of their name. Only the host can say whose row it is.
pub fn person(db: &mut Client, plan: &Plan<'_>, name: &[u8]) -> Result<Option<Kept>, String> {
    kept(db, plan, "name", name)
}

/// Which of these holders have a row in `keys`. Each is a number in hexadecimal digits.
pub fn holders(db: &mut Client, plan: &Plan<'_>, all: &[String]) -> Result<Vec<String>, String> {
    let schema = plan.schema()?;
    let mut tx = db.build_transaction().read_only(true).start().map_err(failure)?;
    configure(&mut tx)?;
    let sql = format!("SELECT encode(k.holder, 'hex') FROM unnest($1::text[]) AS x(holder) JOIN {schema}.{KEPT} k ON k.holder = decode(x.holder, 'hex')");
    let rows = tx.query(&sql, &[&all]).map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// A row of `keys`.
pub struct Kept {
    pub holder: Vec<u8>,
    pub keys: Wrapped,
}

fn kept(db: &mut Client, plan: &Plan<'_>, column: &str, value: &[u8]) -> Result<Option<Kept>, String> {
    let schema = plan.schema()?;
    let mut tx = db.build_transaction().read_only(true).start().map_err(failure)?;
    configure(&mut tx)?;
    if !has(&mut tx, &schema, "contract")? {
        return Ok(None);
    }
    require_format(&mut tx, &schema)?;
    if !installed(&mut tx, plan, &schema)?.is_empty() {
        return Ok(None);
    }
    let row = tx.query_opt(&format!("SELECT holder, mark, sealed FROM {schema}.{KEPT} WHERE {column}=$1"), &[&value]);
    let row = row.map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(row.map(|row| Kept { holder: row.get(0), keys: Wrapped { mark: row.get(1), sealed: row.get(2) } }))
}

fn require_service_row(tx: &mut Transaction<'_>, schema: &str) -> Result<(), String> {
    let held = tx.query_opt(&format!("SELECT FROM {schema}.{KEPT} WHERE holder=$1"), &[&SERVICE]);
    if held.map_err(failure)?.is_none() {
        return Err("The keys of the service are gone, and without them nobody opens a record. Take the table keys from a backup.".into());
    }
    Ok(())
}

fn findings(
    tx: &mut Transaction<'_>,
    plan: &Plan<'_>,
    schema: &str,
) -> Result<Vec<String>, String> {
    let mut issues = drift(tx, plan, schema)?;
    // A view, rule or a compromised policy must never be executed as the
    // administrator. Only inspect the rows after checking the entire catalog.
    if issues.is_empty() {
        let grants = if plan.guarded {
            " AND (grant_epoch > 0 OR grant_digest = '')"
        } else {
            ""
        };
        let sql = format!(
            "SELECT singleton AND storage_format={STORAGE_FORMAT} AND shape=$1 AND proof=$2{grants} FROM {schema}.contract"
        );
        let rows = tx.query(&sql, &plan.contract()).map_err(failure)?;
        if rows.len() != 1 || !rows[0].get::<_, bool>(0) {
            issues.push("Missing or incompatible contract, shape, key confirmation or grant epoch.".into());
        }
        if let Err(why) = require_service_row(tx, schema) {
            issues.push(why);
        }
    }
    Ok(issues)
}

pub fn audit(db: &mut Client, plan: &Plan<'_>) -> Result<Vec<String>, String> {
    Ok(audit_state(db, plan)?.issues)
}

pub struct Audit {
    pub issues: Vec<String>,
    pub grants: Option<GrantState>,
}

// Keep the directory fingerprint out of diagnostics and external reports.
#[derive(PartialEq, Eq)]
pub struct GrantState {
    pub epoch: i64,
    pub split_fenced: bool,
    digest: String,
    /// With the people in the database: what it says about each kind of record.
    rules: Option<Vec<KindRow>>,
}

impl GrantState {
    pub fn new(epoch: i64, digest: String) -> Self {
        Self {
            epoch,
            digest,
            split_fenced: false,
            rules: None,
        }
    }

    pub fn enabled(&self) -> bool {
        !self.split_fenced && self.epoch > 0 && !self.digest.is_empty()
    }

    /// The rules beside the digest of these forms are the ones of the forms.
    pub fn keeps(&self, forms: &Forms<'_>) -> bool {
        let same = |rows: &Vec<KindRow>| {
            forms.kinds.iter().all(|own| rows.iter().any(|row| row.rules() == own.rules()))
        };
        self.digest != forms.digest || self.rules.as_ref().is_some_and(same)
    }

    /// The kinds with records that these forms show to others or name in another way.
    pub fn others(&self, forms: &Forms<'_>) -> Vec<i64> {
        said_otherwise(self.rules.as_deref().unwrap_or_default(), forms)
    }

    pub fn matches(&self, fingerprint: &str) -> bool {
        self.enabled() && self.digest == fingerprint
    }
}

// Call only with a validated schema under the contract lock, after the
// catalog has verified the exact CHECK expression and its enforcement.
fn split_fence(schema: &str) -> String {
    format!(
        "EXISTS (SELECT FROM pg_catalog.pg_constraint
        WHERE conrelid='{schema}.contract'::regclass AND conname='aiv_split_fence')"
    )
}

pub fn audit_state(db: &mut Client, plan: &Plan<'_>) -> Result<Audit, String> {
    let schema = plan.schema()?;
    let mut tx = db
        .build_transaction()
        .isolation_level(IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .map_err(failure)?;
    configure(&mut tx)?;
    // Take the snapshot after any in-flight migration releases both tables.
    // ACCESS SHARE allows concurrent appends in this read-only transaction.
    let lock =
        format!("LOCK TABLE ONLY {schema}.contract, ONLY {schema}.ledger IN ACCESS SHARE MODE");
    if let Err(e) = tx.batch_execute(&lock) {
        return match e.code().map(|c| c.code()) {
            Some("3F000" | "42P01" | "42501" | "42809") => Ok(Audit {
                grants: None,
                issues: vec![
                    "Contract or ledger missing, inaccessible or of the wrong kind.".into(),
                ],
            }),
            _ => Err(failure(e)),
        };
    }
    let issues = findings(&mut tx, plan, &schema)?;
    let grants = if plan.guarded && issues.is_empty() {
        let query = format!(
            "SELECT grant_epoch, grant_digest, {} FROM {schema}.contract WHERE singleton",
            split_fence(&schema)
        );
        let row = tx.query_one(&query, &[]).map_err(failure)?;
        let mut state = GrantState::new(row.get(0), row.get(1));
        state.split_fenced = row.get(2);
        if plan.people {
            state.rules = Some(kind_rows(&mut tx, &schema)?);
        }
        Some(state)
    } else {
        None
    };
    tx.commit().map_err(failure)?;
    Ok(Audit { issues, grants })
}

// All readers take ACCESS SHARE before reading the binding. The operator
// waits for their commits, including replies served from existing receipts.
fn lock_grants<'a>(
    db: &'a mut Client,
    plan: &Plan<'_>,
    schema: &str,
) -> Result<Transaction<'a>, String> {
    if !plan.guarded {
        return Err("A guarded contract is required.".into());
    }
    let mut tx = db
        .build_transaction()
        .isolation_level(IsolationLevel::ReadCommitted)
        .start()
        .map_err(failure)?;
    configure(&mut tx)?;
    tx.batch_execute("SET LOCAL synchronous_commit = on")
        .map_err(failure)?;
    tx.query_one(
        "SELECT pg_advisory_xact_lock(1095325200, hashtext($1))",
        &[&plan.namespace],
    )
    .map_err(failure)?;
    issuer::fence(&mut tx, plan.namespace)?;
    tx.batch_execute(&format!(
        "LOCK TABLE ONLY {schema}.contract IN ACCESS EXCLUSIVE MODE"
    ))
    .map_err(failure)?;
    Ok(tx)
}

/// The row that remembers an activation. Only the host of the service can seal it, for the number
/// after the one that the operator expects.
pub struct Activation {
    pub at: i64,
    pub sealed: Vec<u8>,
}

fn remember(tx: &mut Transaction<'_>, schema: &str, epoch: i64, row: &Activation) -> Result<(), String> {
    let sql = format!(
        "INSERT INTO {schema}.{ACTIVATIONS} (epoch, at, sealed) VALUES ($1, {}, $2)",
        people::moment("$3::bigint")
    );
    tx.execute(&sql, &[&epoch, &row.sealed, &row.at]).map_err(failure)?;
    Ok(())
}

/// A deployment-owned registration pins this single-primary namespace.
/// Disabling grants remains possible even during an issuer outage.
pub fn activate_directory(
    db: &mut Client,
    plan: &Plan<'_>,
    expected: i64,
    digest: &str,
    issuer: Option<&str>,
    own: &Activation,
) -> Result<i64, String> {
    let schema = plan.schema()?;
    let mut tx = lock_grants(db, plan, &schema)?;
    let issues = findings(&mut tx, plan, &schema)?;
    if !issues.is_empty() {
        return Err(issues.join(" "));
    }
    if !digest.is_empty() {
        issuer::require(&mut tx, &schema, issuer)?;
        if let Some(role) = issuer {
            let current = tx
                .query_opt(
                    &format!(
                        "SELECT 1 FROM ONLY aiv_issuer_{}.authority
                          WHERE singleton AND issuer=$1 AND serial>0 AND digest=$2",
                        plan.namespace
                    ),
                    &[&role, &digest],
                )
                .map_err(failure)?;
            if current.is_none() {
                return Err("The issuer has not enabled this directory.".into());
            }
        }
    }
    let sql = format!(
        "UPDATE ONLY {schema}.contract SET grant_epoch=grant_epoch+1, grant_digest=$1
                       WHERE singleton AND grant_epoch=$2 AND NOT {} RETURNING grant_epoch",
        split_fence(&schema)
    );
    let row = tx
        .query_opt(&sql, &[&digest, &expected])
        .map_err(failure)?
        .ok_or("Grant epoch changed. Audit before retrying.")?;
    remember(&mut tx, &schema, row.get(0), own)?;
    tx.commit().map_err(failure)?;
    Ok(row.get(0))
}

fn legacy(tx: &mut Transaction<'_>, namespace: &str) -> Result<bool, String> {
    // Older Kits use this lock when creating or retiring a plaintext namespace.
    tx.query_one("SELECT pg_advisory_xact_lock(1095325200, 0)", &[])
        .map_err(failure)?;
    for table in ["public.aiv_contract_v1", "public.aiv_ledger_v1"] {
        // A view, row filter or inherited table could hide existing history.
        let legacy = tx
            .query_opt("SELECT c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relhasrules
                    AND NOT EXISTS (SELECT FROM pg_inherits i WHERE c.oid IN (i.inhparent, i.inhrelid))
                    AND EXISTS (SELECT FROM pg_attribute a WHERE a.attrelid=c.oid
                        AND a.attname='namespace' AND a.atttypid='text'::regtype
                        AND a.attgenerated='' AND NOT a.attisdropped)
                FROM pg_class c WHERE c.oid=to_regclass($1)", &[&table])
            .map_err(failure)?
            .map(|r| r.get::<_, bool>(0));
        if legacy == Some(false) {
            return Err("Unexpected v1 relation. Inspect legacy storage before deploying.".into());
        }
        if legacy.is_some() {
            let query = format!("SELECT EXISTS (SELECT FROM {table} WHERE namespace = $1)");
            if tx.query_one(&query, &[&namespace]).map_err(failure)?.get(0) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn deploy(db: &mut Client, plan: &Plan<'_>, keys: Option<&Wrapped>) -> Result<(), String> {
    deploy_with_issuer(db, plan, keys, None)
}

/// `keys` are new ones, for a namespace that is not there yet. One that is there keeps its own.
pub fn deploy_with_issuer(
    db: &mut Client,
    plan: &Plan<'_>,
    keys: Option<&Wrapped>,
    issuer: Option<&str>,
) -> Result<(), String> {
    let schema = plan.schema()?;
    let mut tx = db.transaction().map_err(failure)?;
    configure(&mut tx)?;
    tx.batch_execute("SET LOCAL synchronous_commit = on")
        .map_err(failure)?;
    let ready: bool = tx
        .query_one(
            "SELECT current_user = session_user AND current_user <> $1
                AND EXISTS (SELECT FROM pg_roles WHERE rolname=$1 AND rolcanlogin)",
            &[&plan.role],
        )
        .map_err(failure)?
        .get(0);
    if !ready {
        return Err("Provision the service login first and deploy as a separate owner.".into());
    }
    tx.query_one(
        "SELECT pg_advisory_xact_lock(1095325200, hashtext($1))",
        &[&plan.namespace],
    )
    .map_err(failure)?;
    let exists: bool = tx
        .query_one(
            "SELECT EXISTS (SELECT FROM pg_namespace WHERE nspname=$1)",
            &[&schema],
        )
        .map_err(failure)?
        .get(0);
    // The optimistic lookup of wrapped keys happened before the deployment
    // lock. Recheck the declaration before any DDL, even for an upgrade.
    if exists {
        require_format(&mut tx, &schema)?;
    }
    let installed_people = exists
        .then(|| namespace_people(&mut tx, plan.namespace))
        .transpose()?;
    if installed_people.is_some_and(|people| people != plan.people) {
        return Err(elsewhere(plan.people).into());
    }
    if exists && keys.is_some() {
        // A failed catalog check also suppresses the initial key lookup.
        // Report the underlying mismatch instead of suggesting a futile retry.
        let issues = installed(&mut tx, plan, &schema)?;
        if !issues.is_empty() {
            return Err(issues.join(" "));
        }
        require_service_row(&mut tx, &schema)?;
        return Err("The namespace already exists. Retry deployment to read its installed contract and keys.".into());
    }
    if exists && plan.people {
        tx.batch_execute(&people::months(&schema))
            .map_err(failure)?;
    }
    // The first version with pages.
    if exists && plan.sessions && !has(&mut tx, &schema, SESSIONS)? {
        let table = create(&schema, plan.role, plan.people, SESSIONS, SESSION);
        tx.batch_execute(&table.join("; ")).map_err(failure)?;
    }
    if !exists {
        if legacy(&mut tx, plan.namespace)? {
            return Err(
                "This namespace has a plaintext history that this Kit cannot open. Choose a new namespace."
                    .into(),
            );
        }
        tx.batch_execute(
            &ddl(
                &schema,
                plan.role,
                plan.read_only,
                plan.projected,
                plan.guarded,
                plan.people,
                plan.sessions,
            )
            .join("; "),
        )
        .map_err(failure)?;
        let keys = keys.ok_or("The namespace was removed while this command ran. Run it again.")?;
        tx.execute(&insert(&schema, plan.guarded, plan.people), &plan.contract()).map_err(failure)?;
        tx.execute(&hold(&schema, plan.people), &[&SERVICE, &keys.mark, &keys.sealed]).map_err(failure)?;
        if let Some(role) = issuer {
            issuer::install(&mut tx, plan, role)?;
        } else if plan.guarded {
            issuer::require(&mut tx, &schema, None)?;
        }
    } else if plan.guarded {
        issuer::require(&mut tx, &schema, issuer)?;
    }
    let issues = findings(&mut tx, plan, &schema)?;
    if !issues.is_empty() {
        return Err(issues.join(" "));
    }
    tx.commit().map_err(failure)
}

/// What stops a project whose forms keep the people in another place than its namespace.
pub fn elsewhere(rows: bool) -> &'static str {
    match rows {
        true => "This namespace reads its people from the file of the operator, and the forms of this project keep them in the database. Choose a new namespace.",
        false => "This namespace keeps its people in the database, and the forms of this project keep them in a file. Choose a new namespace.",
    }
}

/// Whether this namespace keeps its people as rows. The column says so also while
/// all access is closed.
pub fn namespace_people(
    db: &mut impl GenericClient,
    namespace: &str,
) -> Result<bool, String> {
    db.query_one(
        "SELECT EXISTS (SELECT FROM pg_catalog.pg_attribute a
            JOIN pg_catalog.pg_class c ON c.oid = a.attrelid
            JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = 'aiv_tx_' || $1::text AND c.relname = 'contract'
                AND a.attname = 'people' AND NOT a.attisdropped)",
        &[&namespace],
    )
    .map(|row| row.get(0))
    .map_err(failure)
}

/// One kind of record: its number, the one of the kind above or 0, the lowest role that
/// changes a record, the lowest that shares one, and how many a person can own. Only the host
/// can seal its name and its type.
#[derive(Clone, PartialEq, Eq)]
pub struct KindRow {
    pub kind: i64,
    pub parent: i64,
    pub lowest: i16,
    pub share: String,
    pub owned: i32,
    /// Empty if no value says who may see a record or what its name is. A kind that an operator has
    /// given up has the mark of that here.
    pub said: Vec<u8>,
    pub sealed: Vec<u8>,
}

impl KindRow {
    fn rules(&self) -> (i64, i64, i16, &str, i32) {
        (self.kind, self.parent, self.lowest, &self.share, self.owned)
    }
}

fn kind_rows(tx: &mut Transaction<'_>, schema: &str) -> Result<Vec<KindRow>, String> {
    let query = format!("SELECT kind, parent, lowest, share, owned, said, sealed FROM {schema}.kinds ORDER BY kind");
    let rows = tx.query(&query, &[]).map_err(failure)?;
    let one = |row: postgres::Row| KindRow {
        kind: row.get(0),
        parent: row.get(1),
        lowest: row.get(2),
        share: row.get(3),
        owned: row.get(4),
        said: row.get(5),
        sealed: row.get(6),
    };
    Ok(rows.into_iter().map(one).collect())
}

/// What the forms of a project say about its people and records. An operator activates it.
pub struct Forms<'a> {
    pub digest: &'a str,
    pub kinds: &'a [KindRow],
    /// What `said` has for a kind that is given up. Only the host can make it.
    pub left: &'a [u8],
}

/// What these forms say about a record that the table has in another way: whether everybody may
/// see it, and the digest of its name. `key` is for the operator alone.
pub struct Said {
    pub entity: Vec<u8>,
    pub shown: bool,
    pub name: Vec<u8>,
    /// Its place with `shown` in the seal, or nothing if that stays.
    pub sealed: Vec<u8>,
    pub key: String,
}

/// Why an activation has changed nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Unchanged {
    /// The operator can do something about it.
    Refused(String),
    /// A kind of the forms has so many records and no row, so nobody knows whom they are about.
    Unknown(i64, i64),
    Failed(String),
}

impl<T: Into<String>> From<T> for Unchanged {
    fn from(why: T) -> Self {
        Self::Failed(why.into())
    }
}

/// Open the service for exactly these forms. Every request waits for the change. `leave` has the
/// kinds that the operator gives up: their records stay, and nobody reaches them. Their row stays
/// too, and says under which answers the versions lie. A kind that has records and is neither in
/// the forms nor given up, now or before, stops the change. Other forms can say another thing about
/// a record that is there. `said` reads that from the values of these kinds, which only the host
/// opens, while nobody can write.
pub fn activate_people(
    db: &mut Client,
    plan: &Plan<'_>,
    expected: i64,
    forms: &Forms<'_>,
    own: &Activation,
    leave: &[i64],
    said: impl FnOnce(&[i64]) -> Result<Vec<Said>, String>,
) -> Result<i64, Unchanged> {
    let schema = plan.schema()?;
    let mut tx = lock_grants(db, plan, &schema)?;
    let issues = findings(&mut tx, plan, &schema)?;
    if !issues.is_empty() {
        return Err(issues.join(" ").into());
    }
    let kinds: Vec<_> = forms.kinds.iter().map(|kind| kind.kind).collect();
    // A kind is a number of 64 bits here, and 0 is none. Two kinds with one number would be one.
    let mut known = std::collections::BTreeSet::from([0]);
    if !kinds.iter().all(|kind| known.insert(*kind)) {
        return Err(Unchanged::Refused("Two kinds of record get the same number in the database with this key, so nothing has changed. Give one of them another name.".into()));
    }
    tx.execute(
        &format!(
            "DELETE FROM {schema}.kinds c WHERE c.kind <> ALL ($1::bigint[])
               AND NOT EXISTS (SELECT FROM {schema}.records r WHERE r.kind = c.kind)"
        ),
        &[&kinds],
    )
    .map_err(failure)?;
    // No forms can have these rules, because no kind lies in itself. So a service that names the rules of
    // its forms changes no such record, as if the row were not there. For whoever reads these ones
    // here nobody creates or shares anything by them.
    tx.execute(
        &format!(
            "UPDATE {schema}.kinds c SET parent = c.kind, lowest = 3, share = 'none', owned = 0, said = $3
             WHERE c.kind <> ALL ($1::bigint[]) AND c.kind = ANY ($2::bigint[])"
        ),
        &[&kinds, &leave, &forms.left],
    )
    .map_err(failure)?;
    let others = tx
        .query_one(
            &format!("SELECT EXISTS (SELECT FROM {schema}.kinds c WHERE c.kind <> ALL ($1::bigint[]) AND c.said <> $2)"),
            &[&kinds, &forms.left],
        )
        .map_err(failure)?;
    if others.get(0) {
        return Err("A kind of record without a form has got records. Look again.".into());
    }
    if let Some((kind, records)) = unknown(&mut tx, &schema, &kinds)? {
        return Err(Unchanged::Unknown(kind, records));
    }
    let before = kind_rows(&mut tx, &schema)?;
    for kind in forms.kinds {
        tx.execute(
            &format!(
                "INSERT INTO {schema}.kinds (kind, parent, lowest, share, owned, said, sealed) VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (kind) DO UPDATE SET parent = EXCLUDED.parent, lowest = EXCLUDED.lowest,
                   share = EXCLUDED.share, owned = EXCLUDED.owned, said = EXCLUDED.said, sealed = EXCLUDED.sealed"
            ),
            &[&kind.kind, &kind.parent, &kind.lowest, &kind.share, &kind.owned, &kind.said, &kind.sealed],
        )
        .map_err(failure)?;
    }
    let row = tx
        .query_opt(
            &format!(
                "UPDATE ONLY {schema}.contract SET grant_epoch=grant_epoch+1, grant_digest=$1
                 WHERE singleton AND grant_epoch=$2 RETURNING grant_epoch"
            ),
            &[&forms.digest, &expected],
        )
        .map_err(failure)?
        .ok_or("Grant epoch changed. Audit before retrying.")?;
    let others = said_otherwise(&before, forms);
    if !others.is_empty() {
        say_again(&mut tx, &schema, &said(&others)?)?;
    }
    remember(&mut tx, &schema, row.get(0), own)?;
    tx.commit().map_err(failure)?;
    Ok(row.get(0))
}

/// Reading every record takes time, and most changes of the forms are about something else.
fn said_otherwise(before: &[KindRow], forms: &Forms<'_>) -> Vec<i64> {
    let other = |kind: &&KindRow| before.iter().any(|old| old.kind == kind.kind && old.said != kind.said);
    forms.kinds.iter().filter(other).map(|kind| kind.kind).collect()
}

/// The first of these kinds that has records and no row, and how many. Only the row says under which
/// answers their versions lie, and earlier versions of Aiv deleted the one of a kind that was given up.
/// Nobody counts the records of the others, because every request waits for an activation.
fn unknown(db: &mut impl GenericClient, schema: &str, kinds: &[i64]) -> Result<Option<(i64, i64)>, String> {
    let sql = format!(
        "SELECT x.kind, (SELECT count(*) FROM {schema}.records r WHERE r.kind = x.kind) FROM unnest($1::bigint[]) AS x(kind)
         WHERE NOT EXISTS (SELECT FROM {schema}.kinds c WHERE c.kind = x.kind)
           AND EXISTS (SELECT FROM {schema}.records r WHERE r.kind = x.kind) ORDER BY x.kind LIMIT 1"
    );
    let row = db.query_opt(&sql, &[&kinds]).map_err(failure)?;
    Ok(row.map(|row| (row.get(0), row.get(1))))
}

/// The same before anybody asks for an activation.
pub fn unknown_kind(db: &mut Client, plan: &Plan<'_>, forms: &Forms<'_>) -> Result<Option<(i64, i64)>, String> {
    let kinds: Vec<_> = forms.kinds.iter().map(|kind| kind.kind).collect();
    unknown(db, &plan.schema()?, &kinds)
}

/// How many records of each of these kinds everybody would see after a change that nobody could
/// see before, and how many no longer. With each kind stands whether everybody reads a part of it before
/// the change and after it. What lies in a record that comes or goes is among them. Nobody sees a record
/// as long as its own kind is given up. One around it that is given up hides nothing.
pub fn seen(db: &mut Client, plan: &Plan<'_>, forms: &Forms<'_>, said: &[Said], open: &[(i64, bool, bool)]) -> Result<Vec<(i64, i64, i64)>, String> {
    let schema = plan.schema()?;
    let entities: Vec<_> = said.iter().map(|one| one.entity.clone()).collect();
    let shown: Vec<_> = said.iter().map(|one| one.shown).collect();
    let kinds: Vec<_> = open.iter().map(|(kind, ..)| *kind).collect();
    let (before, after): (Vec<_>, Vec<_>) = open.iter().map(|(_, before, after)| (*before, *after)).unzip();
    let sql = format!(
        "WITH s AS (SELECT r.entity_key, r.shown AS was, coalesce(x.shown, r.shown) AS now FROM {schema}.records r
           LEFT JOIN unnest($1::bytea[], $2::boolean[]) AS x(entity, shown) ON x.entity = r.entity_key),
         o AS (SELECT o.kind, o.was AND c.said <> $4 AS was, o.now FROM unnest($3::bigint[], $5::boolean[], $6::boolean[]) AS o(kind, was, now)
           JOIN {schema}.kinds c ON c.kind = o.kind),
         p AS (SELECT r.kind, bool_and(s.was AND o.was) AS was, bool_and(s.now AND o.now) AS now FROM {schema}.records r
           JOIN o ON o.kind = r.kind CROSS JOIN unnest(r.above || r.entity_key) AS e(entity) JOIN s ON s.entity_key = e.entity
           GROUP BY r.entity_key, r.kind)
         SELECT kind, count(*) FILTER (WHERE now AND NOT was), count(*) FILTER (WHERE was AND NOT now) FROM p GROUP BY kind"
    );
    let rows = db.query(&sql, &[&entities, &shown, &kinds, &forms.left, &before, &after]).map_err(failure)?;
    Ok(rows.iter().map(|row| (row.get(0), row.get(1), row.get(2))).collect())
}

fn say_again(tx: &mut Transaction<'_>, schema: &str, said: &[Said]) -> Result<(), Unchanged> {
    let column = |own: fn(&Said) -> Vec<u8>| said.iter().map(own).collect::<Vec<_>>();
    let (entities, names) = (column(|one| one.entity.clone()), column(|one| one.name.clone()));
    let sealed = column(|one| one.sealed.clone());
    let shown: Vec<_> = said.iter().map(|one| one.shown).collect();
    // A new name can be the old one of another record.
    tx.execute(&format!("UPDATE {schema}.records SET name = '' WHERE entity_key = ANY ($1::bytea[])"), &[&entities])
        .map_err(failure)?;
    // PostgreSQL would refuse the second one without saying which it is.
    let taken = tx
        .query(&format!("SELECT name FROM {schema}.records WHERE name = ANY ($1::bytea[]) AND octet_length(name) = 32"), &[&names])
        .map_err(failure)?;
    let mut known: std::collections::BTreeSet<Vec<u8>> = taken.iter().map(|row| row.get(0)).collect();
    if let Some(one) = said.iter().find(|one| !one.name.is_empty() && !known.insert(one.name.clone())) {
        return Err(Unchanged::Refused(format!(
            "name.field · {} has the same name as another record in the same one, so nothing has changed. Give one of them another text there first, in the service that runs.",
            one.key
        )));
    }
    let set = format!(
        "UPDATE {schema}.records r SET shown = x.shown, name = x.name, sealed = CASE x.sealed WHEN '' THEN r.sealed ELSE x.sealed END
         FROM unnest($1::bytea[], $2::boolean[], $3::bytea[], $4::bytea[]) AS x(entity, shown, name, sealed) WHERE r.entity_key = x.entity"
    );
    tx.execute(&set, &[&entities, &shown, &names, &sealed]).map_err(failure)?;
    Ok(())
}

/// Somebody by their number. If nobody has their name yet, the host has made a row for `keys`
/// that goes in together with whatever they get.
pub struct Person {
    pub number: Vec<u8>,
    pub row: Known,
}

/// The row of a person in `keys`.
pub enum Known {
    New(Named),
    /// The sealed keys as the Kit has read them. Whoever gets something still has the same ones.
    There(Vec<u8>),
}

/// The sealed keys of a person, and the keyed digest of the name in them.
pub struct Named {
    pub sealed: Vec<u8>,
    pub name: Vec<u8>,
}

fn arrive(tx: &mut Transaction<'_>, schema: &str, person: &Person) -> Result<(), String> {
    let holder = people::holder("$1::bytea");
    match &person.row {
        Known::New(Named { sealed, name }) => {
            let sql = people::arrive(schema, [&holder, "$2::bytea", "$3::bytea"]);
            match tx.execute(&sql, &[&person.number, sealed, name]).map_err(failure)? {
                1 => Ok(()),
                _ => Err("Somebody else has just added this person or changed the key, so nothing has changed here. Run the command again.".into()),
            }
        }
        Known::There(sealed) => same(tx, schema, &holder, &person.number, sealed),
    }
}

/// Refuse a change that rests on a row of `keys` which is another one by now.
fn same(tx: &mut Transaction<'_>, schema: &str, holder: &str, whose: &[u8], sealed: &[u8]) -> Result<(), String> {
    let sql = format!("SELECT FROM {schema}.{KEPT} WHERE holder = {holder} AND sealed = $2");
    match tx.query_opt(&sql, &[&whose, &sealed]).map_err(failure)? {
        Some(_) => Ok(()),
        None => Err("Somebody whom this is about has just been closed, erased or renamed, so nothing has changed here. Run the command again.".into()),
    }
}

/// A record that an operator starts, with its owner. The host has sealed every part.
pub struct Start<'a> {
    pub entity: &'a [u8],
    pub kind: i64,
    pub record: &'a [u8],
    pub person: &'a Person,
    pub grant: &'a [u8],
    pub history: &'a [u8],
    /// When, as the host has sealed it.
    pub at: i64,
    /// 3 for its owner. `aivk dev` also gives the lower roles.
    pub role: i16,
    /// The row of `keys` of a record that stands for a person: its holder, the sealed keys and the
    /// digest that finds it. All three are empty for another one.
    pub stands: [Vec<u8>; 3],
    /// The last version that the host has seen, or 0. Nothing if nobody has looked.
    pub seen: Option<i64>,
    /// One version more, in which what was about the former owner has the key of this one: its
    /// request and the version itself.
    pub passed: Option<[Vec<u8>; 2]>,
    /// Whose keys seal that version, each with the row of `keys` as the host has read it.
    pub keys: Vec<[Vec<u8>; 2]>,
}

/// Give a record without a parent to a person, and make it if it is not there. It has no value
/// before its owner stores one. Whoever owned it before has no role in it any more. The answer
/// says whether it is new.
pub fn own_record(db: &mut Client, plan: &Plan<'_>, start: &Start<'_>) -> Result<bool, String> {
    let schema = plan.schema()?;
    let mut tx = change_people(db, plan, &schema)?;
    let rules = tx
        .query_opt(
            // A kind that an operator has given up lies in itself.
            &format!("SELECT parent, owned FROM {schema}.kinds WHERE kind = $1 AND parent <> kind"),
            &[&start.kind],
        )
        .map_err(failure)?
        .ok_or("The forms of this project are not active. Run aivk grants first.")?;
    if (rules.get::<_, i64>(0), rules.get::<_, i32>(1)) != (0, 0) {
        return Err("People create such a record in the service, so an operator gives none away.".into());
    }
    let made = tx
        .execute(
            &format!(
                "INSERT INTO {schema}.records (entity_key, kind, parent, above, seq, shown, name, sealed)
                 VALUES ($1, $2, '', '{{}}', nextval('{schema}.{}'), false, '', $3) ON CONFLICT DO NOTHING",
                people::SEQUENCE
            ),
            &[&start.entity, &start.kind, &start.record],
        )
        .map_err(failure)?;
    tx.execute(
        &format!("DELETE FROM {schema}.grants WHERE entity_key = $1 AND ((role = 3 AND $3::smallint = 3) OR person = $2)"),
        &[&start.entity, &start.person.number, &start.role],
    )
    .map_err(failure)?;
    // After the roles, as in the function that shares. The other way round two could wait for each other.
    arrive(&mut tx, &schema, start.person)?;
    let [holder, sealed, found] = &start.stands;
    if !holder.is_empty() {
        let sql = people::arrive(&schema, ["$1::bytea", "$2::bytea", "$3::bytea"]);
        tx.execute(&sql, &[holder, sealed, found]).map_err(failure)?;
    }
    if let Some(seen) = start.seen {
        // A change that somebody has just begun ends first.
        tx.execute(&people::lock("$1::bytea"), &[&start.entity]).map_err(failure)?;
        let last = format!("SELECT coalesce(max(revision), 0) FROM {schema}.ledger WHERE entity_key = $1");
        if tx.query_one(&last, &[&start.entity]).map_err(failure)?.get::<_, i64>(0) != seen {
            return Err("Somebody has changed this record at this moment, so nothing has changed here. Run the command again.".into());
        }
        for [holder, sealed] in &start.keys {
            same(&mut tx, &schema, "$1::bytea", holder, sealed)?;
        }
        if let Some([request, frame]) = &start.passed {
            let sql = format!("INSERT INTO {schema}.ledger (request_id, entity_key, revision, frame) VALUES ($1, $2, $3, $4)");
            tx.execute(&sql, &[request, &start.entity, &(seen + 1), frame]).map_err(failure)?;
        }
    }
    tx.execute(
        &format!(
            "INSERT INTO {schema}.grants (entity_key, person, kind, parent, role, seq, sealed)
             VALUES ($1, $2, $3, '', $5, nextval('{schema}.{}'), $4)",
            people::SEQUENCE
        ),
        &[&start.entity, &start.person.number, &start.kind, &start.grant, &start.role],
    )
    .map_err(failure)?;
    tx.execute(
        &format!(
            "INSERT INTO {schema}.{} (at, entity_key, person, role, actor, sealed) VALUES ({}, $1, $2, $4, $2, $3)",
            people::HISTORY,
            people::moment("$5::bigint")
        ),
        &[&start.entity, &start.person.number, &start.history, &start.role, &start.at],
    )
    .map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(made == 1)
}

/// The rows of a token, which only the host of the service can seal.
pub struct Token<'a> {
    pub token: &'a [u8],
    pub person: &'a Person,
    pub sealed: &'a [u8],
}

/// What somebody has besides a token that they get now.
#[derive(Debug, PartialEq, Eq)]
pub struct Before {
    pub tokens: i64,
    pub records: i64,
    pub roles: i64,
}

fn change_people<'a>(
    db: &'a mut Client,
    plan: &Plan<'_>,
    schema: &str,
) -> Result<Transaction<'a>, String> {
    let mut tx = db.transaction().map_err(failure)?;
    configure(&mut tx)?;
    // Every command that changes `keys` waits for the others, and so does a deployment. Requests go on.
    tx.query_one("SELECT pg_advisory_xact_lock(1095325200, hashtext($1))", &[&plan.namespace]).map_err(failure)?;
    tx.batch_execute(&format!(
        "SET LOCAL synchronous_commit = on; LOCK TABLE ONLY {schema}.contract IN ACCESS SHARE MODE"
    ))
    .map_err(failure)?;
    let issues = findings(&mut tx, plan, schema)?;
    if !issues.is_empty() {
        return Err(issues.join(" "));
    }
    Ok(tx)
}

/// Another token of the person, and what they had before. Nothing if it belongs to somebody else.
pub fn add_token(db: &mut Client, plan: &Plan<'_>, row: &Token<'_>) -> Result<Option<Before>, String> {
    let schema = plan.schema()?;
    let mut tx = change_people(db, plan, &schema)?;
    arrive(&mut tx, &schema, row.person)?;
    let added = tx
        .execute(
            &format!(
                "INSERT INTO {schema}.tokens AS t (token, person, sealed) VALUES ($1, $2, $3)
                 ON CONFLICT (token) DO UPDATE SET sealed = EXCLUDED.sealed WHERE t.person = EXCLUDED.person"
            ),
            &[&row.token, &row.person.number, &row.sealed],
        )
        .map_err(failure)?;
    if added == 0 {
        return Ok(None);
    }
    let had = tx
        .query_one(
            &format!(
                "SELECT (SELECT count(*) FROM {schema}.tokens WHERE person = $1 AND token <> $2),
                    count(*) FILTER (WHERE role = 3), count(*) FILTER (WHERE role < 3) FROM {schema}.grants WHERE person = $1"
            ),
            &[&row.person.number, &row.token],
        )
        .map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(Some(Before { tokens: had.get(0), records: had.get(1), roles: had.get(2) }))
}

/// Another name for somebody, in their row as it was read. Nobody notices but whoever looks for a
/// name. False if the row is another one by now, or if somebody has the new name.
pub fn rename(db: &mut Client, plan: &Plan<'_>, old: &Kept, new: &Named) -> Result<bool, String> {
    let schema = plan.schema()?;
    let mut tx = change_people(db, plan, &schema)?;
    let changed = tx
        .execute(
            &format!(
                "UPDATE {schema}.{KEPT} k SET sealed = $1, name = $2 WHERE k.holder = $3 AND k.sealed = $4
                   AND NOT EXISTS (SELECT FROM {schema}.{KEPT} o WHERE o.name = $2)"
            ),
            &[&new.sealed, &new.name, &old.holder, &old.keys.sealed],
        )
        .map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(changed == 1)
}

/// Remove one token of the person or all of them. What the person owns stays.
pub fn remove_tokens(
    db: &mut Client,
    plan: &Plan<'_>,
    person: &[u8],
    token: Option<&[u8]>,
) -> Result<u64, String> {
    let schema = plan.schema()?;
    let mut tx = change_people(db, plan, &schema)?;
    let removed = tx
        .execute(
            &format!(
                "DELETE FROM {schema}.tokens WHERE person = $1 AND ($2::bytea IS NULL OR token = $2)"
            ),
            &[&person, &token],
        )
        .map_err(failure)?;
    tx.commit().map_err(failure)?;
    Ok(removed)
}
