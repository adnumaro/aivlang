-- Run in a disposable UTF-8 PostgreSQL 19 database.
-- psql -X -qAt -v ON_ERROR_STOP=1 -f bench/postgres/types.sql
-- This measures stored values and primary keys, not VM memory or throughput.
-- Every table is temporary. All inserts happen after primary key creation.
BEGIN;
SET LOCAL search_path = pg_catalog, pg_temp;
SET LOCAL statement_timeout = '60s';

CREATE TEMP TABLE key_identity (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY);
CREATE TEMP TABLE key_v4 (id uuid DEFAULT uuidv4() PRIMARY KEY);
CREATE TEMP TABLE key_v7 (id uuid DEFAULT uuidv7() PRIMARY KEY);
CREATE TEMP TABLE key_binary (id bytea PRIMARY KEY CHECK (octet_length(id) = 16));
CREATE TEMP TABLE key_text (id text COLLATE "C" PRIMARY KEY);
CREATE TEMP TABLE key_varchar (id varchar(255) COLLATE "C" PRIMARY KEY);

INSERT INTO key_identity SELECT FROM generate_series(1, 100000);
INSERT INTO key_v4 SELECT FROM generate_series(1, 100000);
INSERT INTO key_v7 SELECT FROM generate_series(1, 100000);
-- Ordered synthetic binary and ASCII keys of ULID length. No ULID generator is involved.
INSERT INTO key_binary SELECT decode(lpad(to_hex(i), 32, '0'), 'hex') FROM generate_series(1, 100000) AS i;
INSERT INTO key_text SELECT lpad(i::text, 26, '0') FROM generate_series(1, 100000) AS i;
INSERT INTO key_varchar SELECT id FROM key_text ORDER BY id;

CREATE TEMP TABLE measurements (
    kind text PRIMARY KEY,
    relation regclass NOT NULL,
    rows_count int NOT NULL CHECK (rows_count = 100000),
    value_bytes int NOT NULL
);
INSERT INTO measurements
SELECT 'bigint_identity', 'key_identity'::regclass, count(*), avg(pg_column_size(id)) FROM key_identity
UNION ALL
SELECT 'uuid_v4', 'key_v4', count(*), avg(pg_column_size(id)) FROM key_v4 WHERE uuid_extract_version(id) = 4
UNION ALL
SELECT 'uuid_v7', 'key_v7', count(*), avg(pg_column_size(id)) FROM key_v7 WHERE uuid_extract_version(id) = 7
UNION ALL
SELECT 'synthetic_16_bytea', 'key_binary', count(*), avg(pg_column_size(id)) FROM key_binary
UNION ALL
SELECT 'synthetic_26_text', 'key_text', count(*), avg(pg_column_size(id)) FROM key_text WHERE octet_length(id) = 26
UNION ALL
SELECT 'synthetic_26_varchar_255', 'key_varchar', count(*), avg(pg_column_size(id)) FROM key_varchar WHERE octet_length(id) = 26;

-- Keep the same row layout. Storing both copies in one row can push the
-- combined width over the compression threshold and bias one measurement.
CREATE TEMP TABLE strings (sample text PRIMARY KEY, unrestricted text NOT NULL);
CREATE TEMP TABLE bounded_strings (sample text PRIMARY KEY, bounded varchar(255) NOT NULL);
INSERT INTO strings VALUES
    ('ascii_26', repeat('a', 26)),
    ('ascii_126', repeat('a', 126)),
    ('ascii_127', repeat('a', 127)),
    ('ascii_255', repeat('a', 255)),
    ('precomposed', U&'\00E9'),
    ('decomposed', U&'e\0301'),
    ('rocket', U&'\+01F680'),
    ('rocket_255', repeat(U&'\+01F680', 255));
INSERT INTO bounded_strings SELECT * FROM strings;

-- A length check on text can enforce a strict bound even for trailing spaces.
CREATE TEMP TABLE bounds (source text, bounded varchar(1));
INSERT INTO bounds VALUES ('x ', 'x ');

SELECT jsonb_pretty(jsonb_build_object(
    'postgres', current_setting('server_version'),
    'encoding', current_setting('server_encoding'),
    'block_bytes', current_setting('block_size')::int,
    'scope', 'One insert run per temporary table. One primary key per table. Main heap and B-tree forks only. UUID index sizes can vary.',
    'synthetic', 'Ordered 16-byte binary and 26-digit ASCII keys measure ULID-sized storage only.',
    'keys', (SELECT jsonb_object_agg(kind, jsonb_build_object(
        'rows', rows_count,
        'column_bytes', value_bytes,
        'heap_bytes', pg_relation_size(relation),
        'index_bytes', pg_relation_size(indexrelid)))
        FROM measurements JOIN pg_index ON indrelid = relation AND indisprimary),
    'strings', (SELECT jsonb_object_agg(sample, jsonb_build_object(
        'characters', char_length(unrestricted),
        'utf8_bytes', octet_length(unrestricted),
        'text_bytes', pg_column_size(unrestricted),
        'varchar_255_bytes', pg_column_size(bounded))) FROM strings JOIN bounded_strings USING (sample)),
    'trailing_blank', (SELECT jsonb_build_object(
        'source_length', char_length(source),
        'varchar_1_stored_length', char_length(bounded),
        'passes_strict_max_1', char_length(source) <= 1) FROM bounds),
    'integer_bytes', jsonb_build_object(
        'smallint', pg_column_size(1::smallint),
        'integer', pg_column_size(1::integer),
        'bigint', pg_column_size(1::bigint))
));
ROLLBACK;
