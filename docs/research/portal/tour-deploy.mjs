// The deployment and client examples are templates. The tour never runs them.
export function deployment({h, source, text}) {
  const block = (name, value) => `<div class="example">${source(name, value)}</div>`;
  const step = title => `<h3 class="intro-line">${h(title)}</h3>`;
  return `<p>Use the three files from <a href="#tour-server-setup">Configure a server</a>.
    Replace ${text('PROJECT')} with their directory and run the Kit from the checkout.
    Follow one page from the owner’s write to a member’s filtered read.</p>
    ${step('1 · Inspect the plan offline')}
    ${block('Checked locally · no credentials', `bin/aivk check PROJECT
bin/aivk inspect PROJECT --web
bin/aivk inspect PROJECT --json
AIV_PRIVATE_TERMS=none bin/aivk deploy PROJECT --postgres tour --dry-run`)}
    <p>Find ${text('/pages/{key}')} in OpenAPI and ${text('access.policy')} in the JSON report.
    The SQL plan lets ${text('aiv_tour')} read the contract and ledger and append ledger rows.
    Compare <a href="#tour-postgres-ledger">revision storage</a> and
    <a href="#tour-postgres-reads">field visibility</a>. Each project needs its own fresh namespace.</p>
    <p><strong>Steps 2–5 are illustrative.</strong> The tour checked the plan offline.
    It did not provision PostgreSQL, activate grants, open a listener or send requests.</p>

    ${step('2 · Install the policy as deployment owner')}
    <p>Use the server Kit, OTP 29 and a disposable PostgreSQL 19 database.
    In psql create a dedicated login with no memberships. Set its password at the prompt.
    Use UTF-8 and SCRAM-SHA-256.</p>
    ${block('psql · database owner', String.raw`CREATE ROLE aiv_tour LOGIN NOINHERIT;
\password aiv_tour`)}
    <p>Supply ${text('AIV_ADMIN_DATABASE_URL')} only to the deployer.
    In a separate service environment, supply ${text('AIV_DATABASE_URL')} for ${text('aiv_tour')}.
    Both processes need the same ${text('AIV_TOUR_KEY')} from private storage
    (32 random bytes as 64 hex digits). This example uses a trusted loopback database.
    A remote database needs a DNS hostname and ${text('AIV_PG_CA_FILE')} pointing to its trusted PEM roots.</p>
    ${block('Deployment owner · installs the reviewed plan', 'AIV_PRIVATE_TERMS=none bin/aivk deploy PROJECT --postgres tour')}

    ${step('3 · Link identities to one page')}
    <p>In the operator’s private directory, replace the policy placeholder with the inspected digest.
    Issue two independent random bearers, each 64 lowercase hex characters.
    For each map key use the lowercase SHA-256 digest of the bearer text without a trailing newline.
    Keep the raw bearer with its client.</p>
    ${block('identity.json · private template', `{
  "namespace": "tour",
  "policy": "<access.policy>",
  "tokens": {
    "<owner bearer digest>": "alice",
    "<member bearer digest>": "bob"
  },
  "records": {
    "demo": {
      "owner": "alice",
      "members": ["bob"],
      "editors": [],
      "revision": 0,
      "approvals": []
    }
  }
}`)}
    <p>Set ${text('AIV_IDENTITY_FILE')} in each environment to an absolute path
    outside the project. Give each user a byte-identical copy owned by that user,
    mode ${text('0600')}, regular file, one link. Even a whitespace change needs activation.</p>
    ${block('Service login · read the current grant epoch', 'bin/aivk audit PROJECT --postgres tour --json')}
    <p>Only on a fresh, disabled namespace with ${text('grants.epoch')} equal to zero,
    activate the reviewed file as the operator. If the epoch differs or the reply is lost,
    audit again and review the current binding before proceeding.</p>
    ${block('Deployment owner · activates the file', 'bin/aivk grants PROJECT --postgres tour --expect 0')}

    ${step('4 · Verify the service and start HTTPS')}
    <p>Use the restricted service environment. Require a successful catalog and history audit
    with ${text('active_directory_match')} set to ${text('true')} before starting.</p>
    ${block('Service login · verify the installed policy', 'bin/aivk audit PROJECT --postgres tour --active --deep --json')}
    <p>The descriptor below keeps the default bind address ${text('127.0.0.1')}.
    Provide a PEM chain with the matching leaf certificate first and a separate matching
    unencrypted private key. Give all three files the same ownership, path and permission
    protections as the service identity file.</p>
    ${block('/run/aiv/https.json · service template', `{
  "host": "pages.example.test",
  "cert_file": "/run/aiv/chain.pem",
  "key_file": "/run/aiv/server.pem"
}`)}
    ${block('Service login · TLS 1.3 on loopback', String.raw`bin/aivk serve PROJECT --postgres tour --port 8443 \
  --https /run/aiv/https.json`)}

    ${step('5 · Write as owner and read as member')}
    <p>Prepare separate private curl files for Alice and Bob, mode ${text('0600')}.
    Replace the placeholder in each with that client’s own bearer.
    Point ${text('cacert')} to the CA for the HTTPS listener.</p>
    ${block('owner.curl and member.curl · client template', `noproxy = "*"
resolve = "pages.example.test:8443:127.0.0.1"
cacert = "/run/client/pages-ca.pem"
header = "Authorization: Bearer <client bearer>"`)}
    ${block('Alice · create demo', String.raw`curl -q --config /run/client/owner.curl --http1.1 \
  --fail --request PUT --header 'Content-Type: application/json' \
  --data-binary @- https://pages.example.test:8443/pages/demo <<'JSON'
{
  "id": "save1",
  "version": 0,
  "value": {"title": "First", "notes": "Draft"}
}
JSON`)}
    <p>Version zero requests creation. A successful write returns a receipt for version one.
    After a lost reply, retry the same request with the same ID and actor.
    A new edit needs the current version and a new ID.</p>
    ${block('Bob · read demo', String.raw`curl -q --config /run/client/member.curl --http1.1 \
  --fail https://pages.example.test:8443/pages/demo`)}
    <p>For that first revision, the member response should contain
    ${text('{"key":"demo","version":1,"value":{"title":"First"}}')}.
    The owner’s ${text('notes')} field stays out of Bob’s reply.</p>`;
}
