%% The caller owns the transaction. Only the deployment owner can change
%% subscription history. The receiver can append a signed delivery once.
f_install(Conn,S,Service,Receiver,Proof) ->
    f_restricted(Conn,S,Service,Receiver),
    Role = <<$",Receiver/binary,$">>,
    lists:foreach(fun(SQL) -> pg_query(Conn,SQL,[]) end, [
        <<"CREATE SCHEMA ",S/binary>>,
        <<"REVOKE ALL ON SCHEMA ",S/binary," FROM PUBLIC">>,
        <<"CREATE TABLE ",S/binary,".binding("
          "singleton boolean PRIMARY KEY CHECK(singleton),receiver name NOT NULL,"
          "proof bytea NOT NULL CHECK(octet_length(proof)=32))">>,
        <<"CREATE TABLE ",S/binary,".subscriptions("
          "chapter bytea NOT NULL CHECK(octet_length(chapter)=32),"
          "recipient bytea NOT NULL CHECK(octet_length(recipient)=32),"
          "joined bigint NOT NULL CHECK(joined>=0),left_at bigint CHECK(left_at>=joined),"
          "PRIMARY KEY(chapter,recipient,joined))">>,
        <<"CREATE UNIQUE INDEX ON ",S/binary,".subscriptions(chapter,recipient) WHERE left_at IS NULL">>,
        <<"CREATE TABLE ",S/binary,".inbox("
          "chapter bytea NOT NULL CHECK(octet_length(chapter)=32),"
          "recipient bytea NOT NULL CHECK(octet_length(recipient)=32),"
          "publication bytea NOT NULL CHECK(octet_length(publication)=32),"
          "revision bigint NOT NULL CHECK(revision>0),"
          "proof bytea NOT NULL CHECK(octet_length(proof)=32),"
          "PRIMARY KEY(publication,recipient),UNIQUE(chapter,recipient))">>,
        <<"REVOKE ALL ON ALL TABLES IN SCHEMA ",S/binary," FROM PUBLIC">>,
        <<"GRANT USAGE ON SCHEMA ",S/binary," TO ",Role/binary>>,
        <<"GRANT SELECT ON ALL TABLES IN SCHEMA ",S/binary," TO ",Role/binary>>,
        <<"GRANT INSERT ON ",S/binary,".inbox TO ",Role/binary>>
    ]),
    pg_query(Conn,<<"INSERT INTO ",S/binary,".binding VALUES(true,$1,$2)">>,[Receiver,Proof]),
    f_check(Conn,S,Service,Proof,install).

%% Check the exact schema and table grants, including PUBLIC and grant options.
%% Reject column grants separately. Keep the relations pinned through commit.
f_check(Conn,<<"aiv_followers_",Ns/binary>>=S,Service,Proof,Login) ->
    pg_query(Conn,<<"LOCK TABLE ",S/binary,".binding,",S/binary,".subscriptions,",
                    S/binary,".inbox IN ACCESS SHARE MODE">>,[]),
    #{rows := [[User,Owner,Receiver,Proof,true]]} = pg_query(Conn, <<
        "WITH ns AS (SELECT n.oid,n.nspowner,n.nspacl FROM pg_namespace n "
        "JOIN pg_namespace l ON l.nspname=$2 AND l.nspowner=n.nspowner WHERE n.nspname=$1),"
        "tables AS (SELECT c.* FROM pg_class c JOIN ns ON c.relnamespace=ns.oid WHERE c.relkind<>'i'),"
        "objects AS (SELECT 'schema' AS object,nspacl AS acl FROM ns UNION ALL "
        "SELECT relname::text,relacl FROM tables),"
        "grants AS (SELECT object,a.* FROM objects CROSS JOIN LATERAL aclexplode(acl) a "
        "WHERE a.grantee<>(SELECT nspowner FROM ns)),"
        "expected(object,priv) AS (VALUES ('schema','USAGE'),('binding','SELECT'),"
        "('subscriptions','SELECT'),('inbox','SELECT'),('inbox','INSERT')) "
        "SELECT current_user::text,pg_get_userbyid(ns.nspowner)::text,b.receiver::text,b.proof,"
        "current_user=session_user AND current_setting('synchronous_commit')='on' AND "
        "current_setting('transaction_isolation')='read committed' AND "
        "(SELECT count(*)=3 AND bool_and(c.relkind='r' AND c.relpersistence='p' "
        "AND c.relowner=ns.nspowner AND NOT c.relrowsecurity AND NOT c.relhasrules "
        "AND NOT EXISTS (SELECT FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal) "
        "AND NOT EXISTS (SELECT FROM pg_attribute a WHERE a.attrelid=c.oid AND a.attacl IS NOT NULL)) "
        "FROM tables c) AND "
        "(SELECT count(*)=5 AND bool_and(g.grantor=ns.nspowner AND g.grantee=r.oid "
        "AND NOT g.is_grantable AND (g.object,g.privilege_type) IN (SELECT object,priv FROM expected)) "
        "FROM grants g) "
        "FROM ns CROSS JOIN ",S/binary,".binding b JOIN pg_roles r ON r.rolname=b.receiver WHERE b.singleton"
    >>,[S,pg_schema(Ns)]),
    true = Owner =/= Service andalso Owner =/= Receiver,
    User = case Login of install -> Owner; owner -> Owner; receiver -> Receiver end,
    f_restricted(Conn,S,Service,Receiver,Login).

f_restricted(Conn,S,Service,Receiver) ->
    f_restricted(Conn,S,Service,Receiver,install).

%% Check the dedicated receiver even when an owner is managing subscriptions.
%% It needs no temporary tables, membership, ledger access or other inbox.
%% An existing owner must still be able to process opt-outs during NOLOGIN.
f_restricted(Conn,S,Service,Receiver,Login) ->
    true = Service =/= Receiver,
    #{rows := [[CanLogin,true]]} = pg_query(Conn, <<
        "SELECT a.rolcanlogin,NOT (a.rolsuper OR a.rolbypassrls OR a.rolcreatedb OR "
        "a.rolcreaterole OR a.rolreplication OR has_database_privilege(a.oid,current_database(),'CREATE')) "
        "AND has_database_privilege(a.oid,current_database(),'CONNECT') "
        "AND NOT EXISTS (SELECT FROM pg_database WHERE datdba=a.oid) "
        "AND NOT EXISTS (SELECT FROM pg_auth_members WHERE a.oid IN (member,roleid)) "
        "AND NOT EXISTS (SELECT FROM pg_namespace n WHERE n.nspname !~ '^pg_(toast_)?temp_' AND "
        "(n.nspowner=a.oid OR has_schema_privilege(a.oid,n.oid,'CREATE') OR "
        "(n.nspname ~ '^aiv_(tx|events|followers)_' AND n.nspname<>$2 "
        "AND has_schema_privilege(a.oid,n.oid,'USAGE')))) "
        "AND NOT EXISTS (SELECT FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace "
        "WHERE c.relpersistence<>'t' AND n.nspname NOT IN ('pg_catalog','information_schema','pg_toast',$2) "
        "AND (c.relowner=a.oid OR (c.relkind IN ('r','p','v','m','f') AND "
        "(has_table_privilege(a.oid,c.oid,'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER,MAINTAIN') "
        "OR has_any_column_privilege(a.oid,c.oid,'SELECT,INSERT,UPDATE,REFERENCES'))) "
        "OR (c.relkind='S' AND has_sequence_privilege(a.oid,c.oid,'SELECT,UPDATE,USAGE')))) "
        "AND NOT EXISTS (SELECT FROM pg_proc p JOIN pg_namespace n ON p.pronamespace=n.oid "
        "WHERE n.nspname NOT IN ('pg_catalog','information_schema') AND (p.proowner=a.oid OR "
        "(p.prosecdef AND has_schema_privilege(a.oid,n.oid,'USAGE') "
        "AND has_function_privilege(a.oid,p.oid,'EXECUTE')))) "
        "FROM pg_roles a WHERE a.rolname=$1"
    >>,[Receiver,S]),
    true = CanLogin orelse Login =:= owner,
    ok.
