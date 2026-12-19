-- Research fixture only. Run with psql -X -v ON_ERROR_STOP=1 against a
-- disposable PostgreSQL cluster as its bootstrap administrator. No Aiv data.
-- All objects, role switches and writes belong to one rolled-back transaction.
\set ON_ERROR_STOP on
BEGIN;
SET LOCAL statement_timeout = '5s';
SET LOCAL lock_timeout = '1s';
CREATE ROLE aiv_probe_owner NOLOGIN;
CREATE ROLE aiv_probe_a NOLOGIN;
CREATE ROLE aiv_probe_b NOLOGIN;
CREATE ROLE aiv_probe_publish_a NOLOGIN;
CREATE SCHEMA aiv_probe AUTHORIZATION aiv_probe_owner;
SET LOCAL ROLE aiv_probe_owner;
REVOKE ALL ON SCHEMA aiv_probe FROM PUBLIC;
GRANT USAGE ON SCHEMA aiv_probe TO aiv_probe_a, aiv_probe_b, aiv_probe_publish_a;
CREATE TABLE aiv_probe.item (
    tenant text NOT NULL,
    id bigint NOT NULL,
    stage text NOT NULL CHECK (stage IN ('draft', 'published')),
    PRIMARY KEY (tenant, id)
);
INSERT INTO aiv_probe.item VALUES ('a',1,'draft'), ('b',1,'draft'), ('b',2,'draft');
ALTER TABLE aiv_probe.item ENABLE ROW LEVEL SECURITY;
ALTER TABLE aiv_probe.item FORCE ROW LEVEL SECURITY;
GRANT SELECT ON aiv_probe.item TO aiv_probe_a, aiv_probe_b, aiv_probe_publish_a;
GRANT UPDATE (stage) ON aiv_probe.item TO aiv_probe_publish_a;
CREATE POLICY read_a ON aiv_probe.item FOR SELECT
    TO aiv_probe_a, aiv_probe_publish_a USING (tenant = 'a');
CREATE POLICY read_b ON aiv_probe.item FOR SELECT
    TO aiv_probe_b USING (tenant = 'b');
CREATE POLICY publish_a ON aiv_probe.item FOR UPDATE TO aiv_probe_publish_a
    USING (tenant = 'a' AND stage = 'draft')
    WITH CHECK (tenant = 'a' AND stage = 'published');

-- The function runs as a scoped role, never as the schema owner.
GRANT CREATE ON SCHEMA aiv_probe TO aiv_probe_publish_a;
SET LOCAL ROLE aiv_probe_publish_a;
CREATE FUNCTION aiv_probe.publish(item_id bigint) RETURNS boolean
LANGUAGE SQL SECURITY DEFINER SET search_path = pg_catalog, pg_temp
AS $$
    WITH changed AS (
        UPDATE aiv_probe.item SET stage = 'published' WHERE id = item_id RETURNING 1
    )
    SELECT EXISTS (SELECT FROM changed);
$$;
REVOKE ALL ON FUNCTION aiv_probe.publish(bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION aiv_probe.publish(bigint) TO aiv_probe_a;
SET LOCAL ROLE aiv_probe_owner;
REVOKE CREATE ON SCHEMA aiv_probe FROM aiv_probe_publish_a;
DO $$
BEGIN
    IF EXISTS (SELECT FROM aiv_probe.item) THEN
        RAISE EXCEPTION 'FORCE RLS should restrict the ordinary owner';
    END IF;
END $$;

SET LOCAL ROLE aiv_probe_a;
SET LOCAL aiv.tenant = 'b';
DO $$
BEGIN
    IF (SELECT count(*) FROM aiv_probe.item) <> 1
        OR EXISTS (SELECT FROM aiv_probe.item WHERE tenant <> 'a') THEN
        RAISE EXCEPTION 'role A visibility changed with untrusted input';
    END IF;
    BEGIN
        UPDATE aiv_probe.item SET stage = 'published';
        RAISE EXCEPTION 'direct update unexpectedly permitted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        TRUNCATE aiv_probe.item;
        RAISE EXCEPTION 'truncate unexpectedly permitted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    IF aiv_probe.publish(2) THEN RAISE EXCEPTION 'foreign item published'; END IF;
    IF NOT aiv_probe.publish(1) THEN RAISE EXCEPTION 'first publication failed'; END IF;
    IF aiv_probe.publish(1) THEN RAISE EXCEPTION 'repeat changed a row'; END IF;
END $$;

SET LOCAL ROLE aiv_probe_b;
DO $$
BEGIN
    IF (SELECT count(*) FROM aiv_probe.item) <> 2
        OR EXISTS (SELECT FROM aiv_probe.item WHERE tenant <> 'b' OR stage <> 'draft') THEN
        RAISE EXCEPTION 'tenant B records changed';
    END IF;
    BEGIN
        PERFORM aiv_probe.publish(1);
        RAISE EXCEPTION 'reader unexpectedly has publish authority';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END $$;

RESET ROLE;
DO $$
BEGIN
    IF (SELECT count(*) FROM aiv_probe.item) <> 3
        OR (SELECT count(*) FROM aiv_probe.item WHERE stage = 'published') <> 1 THEN
        RAISE EXCEPTION 'unexpected final rows under bootstrap administrator';
    END IF;
END $$;
ROLLBACK;
