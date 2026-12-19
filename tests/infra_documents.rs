//! Use the same statements against a database and reject incorrect column roles.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SPEC: &str = r#"
table = "articles"
partition = "category"
draft = "working"
live = "published"
revision = "version"
owned = "edited"
created = "created"
updated = "updated"
kinds = ["posts"]
references.posts = ["units label retired", "fixed =item retired"]
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("infra")).unwrap();
    fs::write(root.join("src/main.aivl"), "pub pure main() { Nil }").unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition = 2\nentry = \"main\"\n[modules.main]\nexports = [\"main\"]\n",
    )
    .unwrap();
    fs::write(
        root.join("infra/storage.toml"),
        r#"
[[table]]
name = "articles"
primary = "slug"
columns = ["String slug category working version","String? published created updated","Int edited"]

[[table]]
name = "units"
primary = "id"
columns = ["String id label","Int retired"]
seed = [{id = "leaf", label = "gram", retired = 0}]

[[table]]
name = "fixed"
primary = "id"
columns = ["String id","Int retired"]
seed = [{id = "other", retired = 0}, {id = "hidden", retired = 1}]
"#,
    )
    .unwrap();
    fs::write(root.join("infra/documents.toml"), SPEC).unwrap();
    dir
}

#[test]
fn rejects_mistyped_or_ambiguous_documents() {
    let dir = project();
    for invalid in [
        SPEC.replace("published", "edited"),
        SPEC.replace("working", "version"),
        SPEC.replace("label", "typo"),
        SPEC.replace("=item", "=bad'"),
        SPEC.replace("posts =", "missing ="),
        SPEC.replace("retired", "label"),
    ] {
        fs::write(dir.path().join("infra/documents.toml"), invalid).unwrap();
        let out = Command::new(KIT)
            .arg("generate")
            .arg(dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .contains("I005"),
            "{out:?}"
        );
        assert!(!dir.path().join("build").exists());
    }
}

#[test]
fn applies_only_the_expected_revision_and_preserves_bytes() {
    let dir = project();
    let out = Command::new(KIT)
        .arg("generate")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let out = Command::new("python3")
        .args([
            "-B",
            "-c",
            r#"
from build.aiv_infra import initialize, documents as docs
from aiv_service import Refused
import sqlite3

initialize('data.sqlite')
db = sqlite3.connect('data.sqlite',isolation_level=None)
def refuse(fn,reason):
    try: fn()
    except Refused as e: assert str(e)==reason,str(e)
    else: raise AssertionError(reason)
def save(action, expected, **fields):
    return docs.save(db,dict(action=action,expected=expected,kind='posts',id='p',fields=fields))
refuse(lambda:save('start',None),'transaction_required')
db.execute("BEGIN IMMEDIATE")
assert docs.references(db,'posts') == {'leaf':'gram','other':'item'}
first = save('start',None,b=2,a=1)
assert docs.state(db,'posts','p')['expected'] == first
refuse(lambda:save('start',None),'stale')
refuse(lambda:save('publish',first,id='other'),'invalid_document')
refuse(lambda:save('unknown',first),'bad_action')
second = save('publish',first,a=1,b=2)
assert second != first
def live(): return db.execute('SELECT published FROM articles').fetchone()[0]
assert live()=='{"id":"p","b":2,"a":1}'
refuse(lambda:save('withdraw',first),'stale')
third=save('save',second,a=True,b=2)
assert docs.state(db,'posts','p')['fields']['a'] is True
assert live()=='{"id":"p","b":2,"a":1}'
db.commit()
db.execute("BEGIN IMMEDIATE")
save('withdraw',third)
assert live() is None
db.execute("INSERT INTO fixed VALUES('leaf',0)")
refuse(lambda: docs.references(db,'posts'),'ambiguous_reference')
db.execute("UPDATE articles SET working='[]'")
refuse(lambda: docs.state(db,'posts','p'),'invalid_document')
db.rollback()
assert live()=='{"id":"p","b":2,"a":1}'
db.close()
initialize('data.sqlite')
with sqlite3.connect("data.sqlite") as db:
    db.execute("ALTER TABLE articles ADD COLUMN unrelated INTEGER")
try: initialize('data.sqlite')
except ValueError: pass
else: raise AssertionError("silently accepted incompatible schema")
"#,
        ])
        .current_dir(dir.path())
        .env(
            "PYTHONPATH",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"),
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn draft_cannot_be_renamed_filtered_or_used_to_order_a_read_view() {
    let dir = project();
    let path = dir.path().join("infra/reads.toml");
    let run = |view: &str| {
        fs::write(&path, format!("[read.articles]\n{view}")).unwrap();
        Command::new(KIT)
            .args(["check", "--json"])
            .arg(dir.path())
            .output()
            .unwrap()
    };
    assert!(run("fields='slug published'").status.success());
    let schema = dir.path().join("infra/storage.toml");
    let text = fs::read_to_string(&schema).unwrap();
    fs::write(
        &schema,
        text.replace(
            "primary = \"slug\"",
            "primary = \"slug\"\nreferences.working = {to='articles.slug'}",
        ),
    )
    .unwrap();
    assert!(run("fields='slug published'").status.success());
    for view in [
        "fields='slug'\nfilter.leak='exists articles.working'",
        "fields='published=working'",
        "fields='slug'\nfilter.leak='working'",
        "fields='slug'\norder='working'",
        "fields='alias'\nobject.alias='safe=working'",
        "fields='body'\nfallback.body='working published'",
    ] {
        let out = run(view);
        assert!(!out.status.success());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("I002") && error.contains("private draft"),
            "{out:?}"
        );
    }
}

#[test]
fn concurrent_initializers_share_one_wal_and_one_seed() {
    let dir = project();
    assert!(
        Command::new(KIT)
            .arg("generate")
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let out = Command::new("python3")
        .args([
            "-B",
            "-c",
            r#"
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from threading import Barrier
from build.aiv_infra import initialize
from aiv_service import install
import sqlite3

def start(path):
    ready.wait(timeout=10)
    initialize(path)
    install(path)

with ThreadPoolExecutor(8) as pool:
    for i in range(10):
        ready=Barrier(8)
        path=f"start{i}.sqlite"
        list(pool.map(start,[path]*8))
        with closing(sqlite3.connect(path)) as db:
            assert db.execute('PRAGMA journal_mode').fetchone()==('wal',)
            assert db.execute("SELECT COUNT(*) FROM units").fetchone()==(1,)
            assert db.execute("SELECT COUNT(*) FROM aiv_receipts").fetchone()==(0,)
            assert db.execute("PRAGMA integrity_check").fetchone()==('ok',)
"#,
        ])
        .current_dir(dir.path())
        .env(
            "PYTHONPATH",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"),
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
