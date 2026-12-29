//! A namespace that keeps its people, their grants and its kinds of record as rows. The
//! service login reads them and changes them only through the functions below, which check the
//! contract, the token, the grant on the record or on one above it, and every record that the
//! change rests on, in the statement that writes.
//!
//! PostgreSQL cannot open a seal. So the service opens a row first and names the
//! exact sealed bytes, and a function accepts no other row.
use super::{Column, KEPT};

/// The row of the service in `keys`.
const SERVICE: &str = "'\\x0100000000000000000000000000000000'::bytea";

/// The column `people` is the one place that says which mode a namespace uses. A
/// namespace without it reads its people from the file of the operator.
pub(super) const CONTRACT: &[Column] = &[("people", "text", "(people = 'rows'::text)")];

/// Each person has a row in `keys` beside the one of the service, and so has each record that stands
/// for a person without an account. Every other table has only the number of a person, 16 random
/// bytes, and none has the one of a record. This is the keyed digest of the name of either, by which
/// the service finds the row, or empty. No seal covers it.
pub(super) const NAME: Column = (
    "name",
    "bytea",
    "((octet_length(name) = 0) OR (octet_length(name) = 32))",
);

const ROLE: &str = "((role >= 1) AND (role <= 3))";
/// A sealed value has 41 bytes more than its text, and a text has 64 at least.
const SEALED: &str = "((octet_length(sealed) >= 105) AND (octet_length(sealed) <= 1065))";
/// It holds the names of the records above, or everything that a type can say.
const LARGE: &str = "((octet_length(sealed) >= 105) AND (octet_length(sealed) <= 65577))";
const ENTITY: &str = "(octet_length(entity_key) = 32)";
const PERSON: &str = "(octet_length(person) = 16)";
const KIND: &str = "(kind <> 0)";

pub(super) const TABLES: &[(&str, &[Column])] = &[
    // What the forms say about each kind. `parent` is the kind of the record above, or 0, and
    // `lowest` the role that changes one. `said` is a keyed digest of which field is the name and
    // what a record has to say before everybody may see it, or empty. An operator writes this table.
    (
        "kinds",
        &[
            ("kind", "bigint", KIND),
            ("parent", "bigint", "(parent IS NOT NULL)"),
            ("lowest", "smallint", "((lowest >= 2) AND (lowest <= 3))"),
            (
                "share",
                "text",
                "((share = 'none'::text) OR (share = 'editor'::text) OR (share = 'owner'::text))",
            ),
            ("owned", "integer", "(owned >= 0)"),
            (
                "said",
                "bytea",
                "((octet_length(said) = 0) OR (octet_length(said) = 32))",
            ),
            ("sealed", "bytea", LARGE),
        ],
    ),
    // Where each record lies. `above` has the outermost record first and the parent last.
    // `shown` says whether everybody may see it now, and the seal covers it too. `name` is a keyed
    // digest of the name that no other record in the same one has, or empty. No seal covers it.
    (
        "records",
        &[
            ("entity_key", "bytea", ENTITY),
            ("kind", "bigint", KIND),
            (
                "parent",
                "bytea",
                "((octet_length(parent) = 0) OR (octet_length(parent) = 32))",
            ),
            ("above", "bytea[]", "(cardinality(above) <= 4)"),
            ("seq", "bigint", "(seq > 0)"),
            ("shown", "boolean", "(shown IS NOT NULL)"),
            (
                "name",
                "bytea",
                "((octet_length(name) = 0) OR (octet_length(name) = 32))",
            ),
            ("sealed", "bytea", LARGE),
        ],
    ),
    // How many records of a kind a person owns. Its row is the lock of a creation.
    (
        "people",
        &[
            ("person", "bytea", PERSON),
            ("kind", "bigint", KIND),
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
    // The state now. Role: 1 member, 2 editor, 3 owner. The kind and the parent are the ones of the
    // record, so a list of a person finds its rows in an index and passes no other ones. The seal
    // covers both.
    (
        "grants",
        &[
            ("entity_key", "bytea", ENTITY),
            ("person", "bytea", PERSON),
            ("kind", "bigint", KIND),
            (
                "parent",
                "bytea",
                "((octet_length(parent) = 0) OR (octet_length(parent) = 32))",
            ),
            ("role", "smallint", ROLE),
            ("seq", "bigint", "(seq > 0)"),
            ("sealed", "bytea", SEALED),
        ],
    ),
    // Every change, a month to a partition. Role 0 is a revocation. The host gives the time, and the
    // seal covers it with everything else in the row.
    (
        HISTORY,
        &[
            ("at", "timestamp with time zone", "(at IS NOT NULL)"),
            ("entity_key", "bytea", ENTITY),
            ("person", "bytea", PERSON),
            ("role", "smallint", "((role >= 0) AND (role <= 3))"),
            ("actor", "bytea", "(octet_length(actor) = 16)"),
            ("sealed", "bytea", SEALED),
        ],
    ),
];
pub(super) const HISTORY: &str = "grant_history";
pub(super) const KEYS: &[(&str, &str, &str)] = &[
    ("kinds", "kinds_pkey", "PRIMARY KEY (kind)"),
    ("records", "records_pkey", "PRIMARY KEY (entity_key)"),
    ("people", "people_pkey", "PRIMARY KEY (person, kind)"),
    ("tokens", "tokens_pkey", "PRIMARY KEY (token)"),
    ("grants", "grants_pkey", "PRIMARY KEY (entity_key, person)"),
];
/// What the service login reads besides the contract and the ledger.
pub(super) const READ: &[&str] = &["kinds", "records", "tokens", "grants"];
pub(super) const SEQUENCE: &str = "grant_seq";

/// The time of a change of a role, from the number that the host has sealed: microseconds since
/// 2000, which is how PostgreSQL keeps a time.
pub(super) fn moment(at: &str) -> String {
    format!("timestamptz '2000-01-01 00:00:00+00' + {at} * interval '1 microsecond'")
}

pub(super) fn indexes(schema: &str) -> [String; 8] {
    [
        format!("CREATE UNIQUE INDEX keys_name ON {schema}.{KEPT} USING btree (name) WHERE (octet_length(name) = 32)"),
        format!("CREATE INDEX tokens_person ON {schema}.tokens USING btree (person)"),
        // What a person has a role on in one record, and what they own everywhere.
        format!("CREATE UNIQUE INDEX grants_list ON {schema}.grants USING btree (person, kind, parent, seq)"),
        format!(
            "CREATE UNIQUE INDEX grants_mine ON {schema}.grants USING btree (person, kind, seq) WHERE (role = 3)"
        ),
        format!(
            "CREATE UNIQUE INDEX grants_owner ON {schema}.grants USING btree (entity_key) WHERE (role = 3)"
        ),
        // What lies in one record, and what of it everybody may see.
        format!("CREATE UNIQUE INDEX records_within ON {schema}.records USING btree (kind, parent, seq)"),
        format!(
            "CREATE UNIQUE INDEX records_shown ON {schema}.records USING btree (kind, parent, seq) WHERE shown"
        ),
        format!(
            "CREATE UNIQUE INDEX records_name ON {schema}.records USING btree (name) WHERE (octet_length(name) = 32)"
        ),
    ]
}

/// Only a function that the service login called may use this policy.
pub(super) fn caller(role: &str) -> String {
    format!("(SESSION_USER = '{role}'::name)")
}

/// What such a function can put into `keys`: a person or a record that stands for one, and no other
/// sort of row. No policy lets one change or delete anything there.
pub(super) fn newcomer(role: &str) -> String {
    format!("((SESSION_USER = '{role}'::name) AND ((substr(holder, 1, 1) = '\\x02'::bytea) OR (substr(holder, 1, 1) = '\\x03'::bytea)))")
}

/// The row of a person in `keys`.
pub(super) fn holder(person: &str) -> String {
    format!("'\\x02'::bytea || {person}")
}

/// Put somebody into `keys`, unless their name or their number is there by now. The host has
/// sealed the row with a key of the service, and after a leak there is another one. Each row begins
/// with the number of that key, so the one of the service has to have the same.
pub(super) fn arrive(schema: &str, [holder, sealed, name]: [&str; 3]) -> String {
    format!(
        "INSERT INTO {schema}.{KEPT} (holder, mark, sealed, name) SELECT {holder}, ''::bytea, {sealed}, {name}
    FROM {schema}.{KEPT} s WHERE s.holder = {SERVICE} AND substr(s.sealed, 1, 1) = substr({sealed}, 1, 1) ON CONFLICT DO NOTHING"
    )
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

/// The class of the advisory locks for a record. The first four bytes of its keyed name are the
/// number of one, so two records that share it wait for each other and nothing else happens.
const LOCK: &str = "1095325202";

/// The lock of one record for an operator, after the rows of its roles as in the functions below.
pub(super) fn lock(entity: &str) -> String {
    format!("SELECT pg_advisory_xact_lock({LOCK}, substr({entity}, 1, 4)::integer)")
}

/// Take the locks of the records that a change rests on, of the one that it changes and of its
/// name, always
/// in the order of their numbers. Two changes can then never wait for each other. After the
/// wait the next statement sees what the other one has committed.
fn locks(own: &[&str]) -> String {
    let number = |entity: &str| format!("substr({entity}, 1, 4)::integer");
    let own = own.iter().map(|own| format!(" UNION ALL SELECT {}, true WHERE {own} <> ''::bytea", number(own)));
    let own: String = own.collect();
    format!(
        "FOR held IN SELECT x.n, bool_or(x.own) AS own FROM (
      SELECT {} AS n, false AS own FROM unnest(a_given) AS e{own}) AS x GROUP BY x.n ORDER BY x.n LOOP
    IF held.own THEN PERFORM pg_advisory_xact_lock({LOCK}, held.n);
    ELSE PERFORM pg_advisory_xact_lock_shared({LOCK}, held.n);
    END IF;
  END LOOP;",
        number("e")
    )
}

/// The answers: 0 refused, 1 done, 2 something has changed since the service read it, 3 the name
/// or the request is there already, 4 the person has enough.
pub(super) fn functions(schema: &str) -> [Function; 3] {
    // The connection sets these settings. A commit is as durable as they say when
    // the statement ends, so a function can only refuse other ones.
    let open = "k.singleton AND k.people = 'rows' AND k.proof = a_proof
      AND k.grant_epoch > 0 AND k.grant_digest <> '' AND k.grant_digest = a_policy
      AND current_setting('synchronous_commit') = 'on'
      AND current_setting('statement_timeout') <> '0'
      AND current_setting('transaction_isolation') = 'read committed'";
    // The token stays locked until the end, so a revocation waits for this change and for no
    // other one. The same holds for the grant.
    let known = format!(
        "SELECT t.person INTO p FROM {schema}.contract k, {schema}.tokens t
    WHERE {open}
      AND t.token = sha256(a_token) AND t.sealed = a_token_sealed
    FOR KEY SHARE OF t;
  IF NOT FOUND THEN RETURN {{}}; END IF;"
    );
    // The service names the rules of its forms for this kind. Other ones in the table stop it.
    let rules = "a_rules = concat_ws(' ', c.parent, c.lowest, c.share, c.owned)";
    let latest = |entity: &str| {
        format!("(SELECT l.revision FROM {schema}.ledger l WHERE l.entity_key = {entity} ORDER BY l.revision DESC LIMIT 1)")
    };
    // Whether a record that the service has read is another one by now.
    let moved = format!(
        "EXISTS (SELECT FROM unnest(a_given, a_seen) AS x(e, v) WHERE x.v IS DISTINCT FROM {})",
        latest("x.e")
    );
    // Whether a record has another owner by now than the one whose key seals what is about them.
    let others = format!(
        "EXISTS (SELECT FROM unnest(a_owned, a_owners) AS x(e, p) WHERE NOT EXISTS (
      SELECT FROM {schema}.grants g WHERE g.entity_key = x.e AND g.person = x.p AND g.role = 3))"
    );
    // Whether the row of somebody whose key seals a part is another one by now: they are closed, erased
    // or back again. Whoever erases somebody waits for every call that has begun, so none that has
    // the key stores anything afterwards.
    let turned = format!(
        "EXISTS (SELECT FROM unnest(a_whose, a_rows) AS x(h, s) WHERE NOT EXISTS (
      SELECT FROM {schema}.{KEPT} k WHERE k.holder = x.h AND k.sealed = x.s))"
    );
    // The role here, or the one in a record above, where an owner counts as an editor.
    let role = format!(
        "SELECT CASE WHEN g.entity_key = a_entity THEN g.role ELSE least(g.role, 2) END INTO mine
    FROM {schema}.grants g WHERE g.person = p AND g.entity_key = a_grant AND g.sealed = a_grant_sealed
      AND (a_grant = a_entity OR a_grant = ANY (line)) FOR SHARE;"
    );
    let line = format!(
        "SELECT r.kind, r.above INTO own, line FROM {schema}.records r WHERE r.entity_key = a_entity;"
    );
    let at = moment("a_at");
    [
        Function {
            name: "write",
            arguments: "a_proof text, a_policy text, a_rules text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_grant bytea, a_grant_sealed bytea, a_request bytea, a_revision bigint, a_frame bytea, a_shown boolean, a_line bytea, a_name bytea, a_given bytea[], a_seen bigint[], a_owned bytea[], a_owners bytea[], a_whose bytea[], a_rows bytea[]",
            result: "integer",
            language: "plpgsql",
            body: format!(
                "
DECLARE p bytea; own bigint; line bytea[]; mine integer; held record;
BEGIN
  {}
  {line}
  {role}
  IF (mine >= (SELECT c.lowest FROM {schema}.kinds c WHERE c.kind = own AND {rules})) IS NOT TRUE THEN RETURN 0; END IF;
  {}
  IF {moved} OR {others} OR {turned} OR a_revision <> 1 + coalesce({}, 0) THEN RETURN 2; END IF;
  IF EXISTS (SELECT FROM {schema}.records r WHERE r.name = a_name AND octet_length(r.name) = 32
      AND r.entity_key <> a_entity) THEN RETURN 3; END IF;
  INSERT INTO {schema}.ledger (request_id, entity_key, revision, frame)
    VALUES (a_request, a_entity, a_revision, a_frame) ON CONFLICT DO NOTHING;
  IF NOT FOUND THEN RETURN 3; END IF;
  UPDATE {schema}.records SET name = a_name WHERE entity_key = a_entity AND name <> a_name;
  IF octet_length(a_line) > 0 THEN
    UPDATE {schema}.records SET shown = a_shown, sealed = a_line WHERE entity_key = a_entity;
  END IF;
  RETURN 1;
END ",
                known.replace("{}", "0"),
                locks(&["a_entity", "a_name"]),
                latest("a_entity")
            ),
        },
        // The count in the row of the person costs the same for any number of records. Nothing
        // is ever deleted or moved, so a record above needs no lock.
        Function {
            name: "create_record",
            arguments: "a_proof text, a_policy text, a_rules text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_kind bigint, a_parent bytea, a_above bytea[], a_record bytea, a_shown boolean, a_name bytea, a_grant bytea, a_grant_sealed bytea, a_request bytea, a_frame bytea, a_given bytea[], a_seen bigint[], a_sealed bytea, a_history bytea, a_at bigint, a_owned bytea[], a_owners bytea[], a_whose bytea[], a_rows bytea[], a_holder bytea, a_keys bytea, a_found bytea",
            result: "integer",
            language: "plpgsql",
            body: format!(
                "
DECLARE p bytea; upper bigint; low integer; most integer; had integer; held record;
BEGIN
  {}
  SELECT c.parent, c.lowest, c.owned INTO upper, low, most FROM {schema}.kinds c WHERE c.kind = a_kind AND {rules};
  IF NOT FOUND THEN RETURN 0; END IF;
  IF upper = 0 THEN
    IF most = 0 OR a_parent <> ''::bytea OR cardinality(a_above) <> 0 THEN RETURN 0; END IF;
  ELSIF NOT EXISTS (SELECT FROM {schema}.records r
      WHERE r.entity_key = a_parent AND r.kind = upper AND r.above || r.entity_key = a_above) THEN
    RETURN 0;
  END IF;
  IF most = 0 THEN
    PERFORM 1 FROM {schema}.grants g WHERE g.person = p AND g.entity_key = a_grant
      AND g.sealed = a_grant_sealed AND a_grant = ANY (a_above) AND least(g.role, 2) >= low FOR SHARE;
    IF NOT FOUND THEN RETURN 0; END IF;
  END IF;
  {}
  IF {moved} OR {others} OR {turned} THEN RETURN 2; END IF;
  IF most > 0 THEN
    INSERT INTO {schema}.people (person, kind, owned) VALUES (p, a_kind, 0) ON CONFLICT DO NOTHING;
    SELECT o.owned INTO had FROM {schema}.people o WHERE o.person = p AND o.kind = a_kind FOR NO KEY UPDATE;
  END IF;
  IF EXISTS (SELECT FROM {schema}.ledger l WHERE l.request_id = a_request)
      OR EXISTS (SELECT FROM {schema}.records r WHERE r.entity_key = a_entity)
      OR EXISTS (SELECT FROM {schema}.records r WHERE r.name = a_name AND octet_length(r.name) = 32) THEN RETURN 3; END IF;
  IF had >= most THEN RETURN 4; END IF;
  INSERT INTO {schema}.ledger (request_id, entity_key, revision, frame)
    VALUES (a_request, a_entity, 1, a_frame) ON CONFLICT DO NOTHING;
  IF NOT FOUND THEN RETURN 3; END IF;
  IF octet_length(a_holder) > 0 THEN
    {};
    IF NOT FOUND THEN RAISE unique_violation; END IF;
  END IF;
  INSERT INTO {schema}.records (entity_key, kind, parent, above, seq, shown, name, sealed)
    VALUES (a_entity, a_kind, a_parent, a_above, nextval('{schema}.{SEQUENCE}'), a_shown, a_name, a_record);
  IF most > 0 THEN
    UPDATE {schema}.people SET owned = owned + 1 WHERE person = p AND kind = a_kind;
    INSERT INTO {schema}.grants (entity_key, person, kind, parent, role, seq, sealed)
      VALUES (a_entity, p, a_kind, a_parent, 3, nextval('{schema}.{SEQUENCE}'), a_sealed);
    INSERT INTO {schema}.{HISTORY} (at, entity_key, person, role, actor, sealed)
      VALUES ({at}, a_entity, p, 3, p, a_history);
  END IF;
  RETURN 1;
END ",
                known.replace("{}", "0"),
                locks(&["a_name"]),
                arrive(schema, ["a_holder", "a_keys", "a_found"])
            ),
        },
        // Somebody gives only roles below their own, and changes only people below
        // them. Whoever does not own the record can leave it. If nobody has the name
        // yet, the row of a new person comes along and goes in with the role. Without a digest it is
        // the row of whoever has the name, and it has to be the same still. The answer for whoever asked
        // is the same.
        Function {
            name: "share",
            arguments: "a_proof text, a_policy text, a_rules text, a_token bytea, a_token_sealed bytea, a_entity bytea, a_grant bytea, a_grant_sealed bytea, a_person bytea, a_role smallint, a_sealed bytea, a_history bytea, a_at bigint, a_keys bytea, a_name bytea",
            result: "integer",
            language: "plpgsql",
            body: format!(
                "
DECLARE p bytea; own bigint; line bytea[]; mine integer; had integer;
BEGIN
  {}
  {line}
  IF NOT FOUND THEN RETURN 0; END IF;
  IF a_person = p THEN
    IF a_role <> 0 THEN RETURN 0; END IF;
    DELETE FROM {schema}.grants g WHERE g.person = p AND g.entity_key = a_entity
      AND g.sealed = a_grant_sealed AND g.role < 3;
    IF NOT FOUND THEN RETURN 0; END IF;
  ELSE
    {role}
    IF (mine >= (SELECT CASE c.share WHEN 'owner' THEN 3 WHEN 'editor' THEN 2 ELSE 4 END
        FROM {schema}.kinds c WHERE c.kind = own AND {rules})) IS NOT TRUE
      OR a_role < 0 OR a_role >= mine THEN RETURN 0; END IF;
    SELECT g.role INTO had FROM {schema}.grants g
      WHERE g.entity_key = a_entity AND g.person = a_person FOR UPDATE;
    IF had >= mine THEN RETURN 0; END IF;
    IF a_role = 0 THEN
      DELETE FROM {schema}.grants g
        WHERE g.entity_key = a_entity AND g.person = a_person AND g.role < mine;
      IF NOT FOUND THEN
        RETURN (NOT EXISTS (SELECT FROM {schema}.grants g
          WHERE g.entity_key = a_entity AND g.person = a_person))::integer;
      END IF;
    ELSE
      IF octet_length(a_name) = 32 AND had IS NULL THEN
        {};
        IF NOT FOUND THEN RETURN 2; END IF;
      ELSIF NOT EXISTS (SELECT FROM {schema}.{KEPT} k WHERE k.holder = {} AND k.sealed = a_keys) THEN RETURN 2;
      END IF;
      INSERT INTO {schema}.grants AS g (entity_key, person, kind, parent, role, seq, sealed)
        VALUES (a_entity, a_person, own, coalesce(line[cardinality(line)], ''::bytea), a_role, nextval('{schema}.{SEQUENCE}'), a_sealed)
        ON CONFLICT (entity_key, person) DO UPDATE SET role = EXCLUDED.role, kind = EXCLUDED.kind, parent = EXCLUDED.parent, sealed = EXCLUDED.sealed
          WHERE g.role < mine;
      IF NOT FOUND THEN RETURN 0; END IF;
      IF had = a_role THEN RETURN 1; END IF;
    END IF;
  END IF;
  INSERT INTO {schema}.{HISTORY} (at, entity_key, person, role, actor, sealed)
    VALUES ({at}, a_entity, a_person, a_role, p, a_history);
  RETURN 1;
END ",
                known.replace("{}", "0"),
                arrive(schema, [&holder("a_person"), "a_keys", "a_name"]),
                holder("a_person")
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
