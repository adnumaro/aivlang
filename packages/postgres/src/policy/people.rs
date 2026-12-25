//! A namespace that keeps its people and their grants as rows. The service login
//! reads them and changes them only through the functions below, which check the
//! contract, the token and the grant in the statement that writes.
//!
//! PostgreSQL cannot open a seal. So the service opens a row first and names the
//! exact sealed bytes, and a function accepts no other row.
use super::Column;

/// The column `people` is the one place that says which mode a namespace uses. A
/// namespace without it reads its people from the file of the operator.
pub(super) const CONTRACT: &[Column] = &[
    ("people", "text", "(people = 'rows'::text)"),
    (
        "share",
        "text",
        "((share = 'none'::text) OR (share = 'editor'::text) OR (share = 'owner'::text))",
    ),
    ("owned", "integer", "(owned >= 0)"),
];

const ROLE: &str = "((role >= 1) AND (role <= 3))";
const SEALED: &str = "((octet_length(sealed) >= 29) AND (octet_length(sealed) <= 1024))";
const ENTITY: &str = "(octet_length(entity_key) = 32)";
const PERSON: &str = "(octet_length(person) = 32)";

pub(super) const TABLES: &[(&str, &[Column])] = &[
    // How many records a person owns. Its row is the lock of a creation.
    (
        "people",
        &[
            ("person", "bytea", PERSON),
            ("owned", "integer", "(owned >= 0)"),
        ],
    ),
    // The service sends a value of which the row keeps the SHA-256.
    (
        "tokens",
        &[
            ("token", "bytea", "(octet_length(token) = 32)"),
            ("person", "bytea", PERSON),
            ("sealed", "bytea", SEALED),
        ],
    ),
    // The state now. Role: 1 member, 2 editor, 3 owner.
    (
        "grants",
        &[
            ("entity_key", "bytea", ENTITY),
            ("person", "bytea", PERSON),
            ("role", "smallint", ROLE),
            ("seq", "bigint", "(seq > 0)"),
            ("sealed", "bytea", SEALED),
        ],
    ),
    // Every change, a month to a partition. Role 0 is a revocation.
    (
        HISTORY,
        &[
            ("at", "timestamp with time zone", "(at IS NOT NULL)"),
            ("entity_key", "bytea", ENTITY),
            ("person", "bytea", PERSON),
            ("role", "smallint", "((role >= 0) AND (role <= 3))"),
            ("actor", "bytea", "(octet_length(actor) = 32)"),
            ("sealed", "bytea", SEALED),
        ],
    ),
];
pub(super) const HISTORY: &str = "grant_history";
pub(super) const KEYS: &[(&str, &str, &str)] = &[
    ("people", "people_pkey", "PRIMARY KEY (person)"),
    ("tokens", "tokens_pkey", "PRIMARY KEY (token)"),
    ("grants", "grants_pkey", "PRIMARY KEY (entity_key, person)"),
];
/// What the service login reads besides the contract and the ledger.
pub(super) const READ: &[&str] = &["tokens", "grants"];
pub(super) const SEQUENCE: &str = "grant_seq";

pub(super) fn indexes(schema: &str) -> [String; 3] {
    [
        format!("CREATE INDEX tokens_person ON {schema}.tokens USING btree (person)"),
        format!("CREATE UNIQUE INDEX grants_list ON {schema}.grants USING btree (person, seq)"),
        format!(
            "CREATE UNIQUE INDEX grants_owner ON {schema}.grants USING btree (entity_key) WHERE (role = 3)"
        ),
    ]
}

/// Only a function that the service login called may use this policy.
pub(super) fn caller(role: &str) -> String {
    format!("(SESSION_USER = '{role}'::name)")
}

pub(super) struct Function {
    pub name: &'static str,
    pub arguments: &'static str,
    pub result: &'static str,
    pub language: &'static str,
    pub body: String,
}

/// The connection limits the whole statement, with every wait of a function in it.
/// A limit for each wait here would add up.
pub(super) const SETTINGS: [(&str, &str); 2] = [
    ("search_path", "pg_catalog, pg_temp"),
    ("row_security", "on"),
];

pub(super) fn functions(schema: &str) -> [Function; 3] {
    // The connection sets these settings. A commit is as durable as they say when
    // the statement ends, so a function can only refuse other ones.
    let open = "k.singleton AND k.people = 'rows' AND k.proof = a_proof
      AND k.grant_epoch > 0 AND k.grant_digest <> '' AND k.grant_digest = a_policy
      AND current_setting('synchronous_commit') = 'on'
      AND current_setting('statement_timeout') <> '0'
      AND current_setting('transaction_isolation') = 'read committed'";
    let token = "t.token = sha256(a_token) AND t.sealed = a_token_sealed";
    let grant = "g.person = t.person AND g.entity_key = a_entity AND g.sealed = a_grant_sealed";
    [
        // The grant and the token stay locked until the revision is there. So a
        // revocation waits for this write and for no other one.
        Function {
            name: "write",
            arguments: "a_proof text, a_policy text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_grant_sealed bytea, a_least smallint, a_request bytea, a_revision bigint, a_frame bytea",
            result: "bigint",
            language: "sql",
            body: format!(
                "
  WITH who AS (
    SELECT g.entity_key FROM {schema}.contract k, {schema}.tokens t, {schema}.grants g
    WHERE {open}
      AND {token}
      AND {grant} AND g.role >= a_least
      AND a_revision = 1 + (SELECT l.revision FROM {schema}.ledger l
        WHERE l.entity_key = a_entity ORDER BY l.revision DESC LIMIT 1)
    FOR SHARE OF g FOR KEY SHARE OF t)
  INSERT INTO {schema}.ledger (request_id, entity_key, revision, frame)
  SELECT a_request, who.entity_key, a_revision, a_frame FROM who
  ON CONFLICT DO NOTHING RETURNING revision
"
            ),
        },
        // The count in the row of the person costs the same for any number of records.
        Function {
            name: "create_record",
            arguments: "a_proof text, a_policy text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_request bytea, a_frame bytea, a_sealed bytea, a_history bytea, a_most integer",
            result: "boolean",
            language: "plpgsql",
            body: format!(
                "
DECLARE p bytea;
BEGIN
  SELECT o.person INTO p FROM {schema}.contract k, {schema}.tokens t, {schema}.people o
    WHERE {open}
      AND {token}
      AND k.owned = a_most
      AND o.person = t.person AND o.owned < a_most
    FOR NO KEY UPDATE OF o FOR KEY SHARE OF t;
  IF NOT FOUND THEN RETURN false; END IF;
  INSERT INTO {schema}.ledger (request_id, entity_key, revision, frame)
    VALUES (a_request, a_entity, 1, a_frame) ON CONFLICT DO NOTHING;
  IF NOT FOUND THEN RETURN false; END IF;
  UPDATE {schema}.people SET owned = owned + 1 WHERE person = p;
  INSERT INTO {schema}.grants (entity_key, person, role, seq, sealed)
    VALUES (a_entity, p, 3, nextval('{schema}.{SEQUENCE}'), a_sealed);
  INSERT INTO {schema}.{HISTORY} (at, entity_key, person, role, actor, sealed)
    VALUES (now(), a_entity, p, 3, p, a_history);
  RETURN true;
END "
            ),
        },
        // Somebody gives only roles below their own, and changes only people below
        // them. Whoever does not own the record can leave it. The function never says
        // whether the service knows the other person.
        Function {
            name: "share",
            arguments: "a_proof text, a_policy text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_grant_sealed bytea, a_person bytea, a_role smallint, a_sealed bytea, a_history bytea, a_share text",
            result: "boolean",
            language: "plpgsql",
            body: format!(
                "
DECLARE p bytea; mine smallint; had smallint;
BEGIN
  SELECT t.person INTO p FROM {schema}.contract k, {schema}.tokens t
    WHERE {open}
      AND {token}
      AND k.share = a_share
    FOR KEY SHARE OF t;
  IF NOT FOUND THEN RETURN false; END IF;
  IF a_person = p THEN
    IF a_role <> 0 THEN RETURN false; END IF;
    DELETE FROM {schema}.grants g WHERE g.person = p AND g.entity_key = a_entity
      AND g.sealed = a_grant_sealed AND g.role < 3;
    IF NOT FOUND THEN RETURN false; END IF;
  ELSE
    SELECT g.role INTO mine FROM {schema}.grants g
      WHERE g.person = p AND g.entity_key = a_entity AND g.sealed = a_grant_sealed
        AND g.role >= CASE a_share WHEN 'owner' THEN 3 WHEN 'editor' THEN 2 ELSE 4 END
      FOR SHARE;
    IF NOT FOUND OR a_role < 0 OR a_role >= mine THEN RETURN false; END IF;
    SELECT g.role INTO had FROM {schema}.grants g
      WHERE g.entity_key = a_entity AND g.person = a_person FOR UPDATE;
    IF had >= mine THEN RETURN false; END IF;
    IF a_role = 0 THEN
      DELETE FROM {schema}.grants g
        WHERE g.entity_key = a_entity AND g.person = a_person AND g.role < mine;
      IF NOT FOUND THEN
        RETURN NOT EXISTS (SELECT FROM {schema}.grants g
          WHERE g.entity_key = a_entity AND g.person = a_person);
      END IF;
    ELSE
      INSERT INTO {schema}.grants AS g (entity_key, person, role, seq, sealed)
        VALUES (a_entity, a_person, a_role, nextval('{schema}.{SEQUENCE}'), a_sealed)
        ON CONFLICT (entity_key, person) DO UPDATE SET role = EXCLUDED.role, sealed = EXCLUDED.sealed
          WHERE g.role < mine;
      IF NOT FOUND THEN RETURN false; END IF;
      IF had = a_role THEN RETURN true; END IF;
    END IF;
  END IF;
  INSERT INTO {schema}.{HISTORY} (at, entity_key, person, role, actor, sealed)
    VALUES (now(), a_entity, a_person, a_role, p, a_history);
  RETURN true;
END "
            ),
        },
    ]
}

/// Everything beside the tables, in the order in which it can be created.
pub(super) fn ddl(schema: &str, role: &str) -> Vec<String> {
    let mut all = vec![format!("CREATE SEQUENCE {schema}.{SEQUENCE}")];
    all.extend(indexes(schema));
    all.push(format!(
        "CREATE TABLE {schema}.{HISTORY}_default PARTITION OF {schema}.{HISTORY} DEFAULT"
    ));
    all.push(months(schema));
    let settings = SETTINGS.map(|(name, value)| match name {
        "search_path" => format!("SET {name} = {value}"),
        _ => format!("SET {name} = '{value}'"),
    });
    for f in functions(schema) {
        let (name, arguments) = (f.name, f.arguments);
        all.extend([
            format!(
                "CREATE FUNCTION {schema}.{name}({arguments}) RETURNS {} LANGUAGE {} SECURITY DEFINER {} AS $aiv${}$aiv$",
                f.result,
                f.language,
                settings.join(" "),
                f.body
            ),
            format!("REVOKE ALL ON FUNCTION {schema}.{name} FROM PUBLIC"),
            format!(r#"GRANT EXECUTE ON FUNCTION {schema}.{name} TO "{role}""#),
        ]);
    }
    all
}

/// This month and the next 23. A later change still has the default partition, and
/// every deployment adds the months that are missing.
pub(super) fn months(schema: &str) -> String {
    format!(
        "DO $aiv$
DECLARE m timestamp;
BEGIN
  FOR i IN 0..23 LOOP
    m := date_trunc('month', now() AT TIME ZONE 'UTC') + make_interval(months => i);
    BEGIN
      EXECUTE format('CREATE TABLE IF NOT EXISTS {schema}.{HISTORY}_%s PARTITION OF {schema}.{HISTORY} FOR VALUES FROM (%L) TO (%L)',
        to_char(m, 'YYYY_MM'), m::text || '+00', (m + interval '1 month')::text || '+00');
    EXCEPTION WHEN check_violation THEN NULL;
    END;
  END LOOP;
END $aiv$"
    )
}
