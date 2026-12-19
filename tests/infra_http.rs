//! Exercise the generated listener and the contract/worker publication boundary.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CUSTOM: &str = r#"
mount = "/api"
database = "books.sqlite"
aliases = { "/files/*.jpg" = "/api/images" }
stateless = ["read"]
[plans.assets]
read = "size:Positive flag:Bool key:Relative hash:Digest headers:Pairs"
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/notebook");
    for name in [
        "aiv.toml",
        "src/main.aivl",
        "infra/storage.toml",
        "infra/reads.toml",
        "infra/http.toml",
    ] {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(sample.join(name), path).unwrap();
    }
    dir
}

fn kit(root: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(KIT).args(args).arg(root).output().unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn python(root: &Path, code: &str, success: bool) {
    let out = Command::new("python3")
        .args(["-B", "-c", code, KIT])
        .current_dir(root)
        .env(
            "PYTHONPATH",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime"),
        )
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    if !success {
        assert!(String::from_utf8_lossy(&out.stderr).contains("Rebuild with aivk"));
    }
}

#[test]
fn standalone_http_from_only_aiv_and_typed_contracts() {
    let dir = project();
    python(
        dir.path(),
        r#"
import http.client,json,subprocess,sys,selectors,sqlite3
from pathlib import Path
for run in range(2):
    child = subprocess.Popen([sys.argv[1],"serve","--state","data","--workers","1"],stdout=subprocess.PIPE,text=True)
    try:
        with selectors.DefaultSelector() as ready:
            ready.register(child.stdout, selectors.EVENT_READ)
            assert ready.select(25), 'listener startup timed out'
        origin = child.stdout.readline().strip()
        assert origin.startswith("http://127.0.0.1:"), origin
        for method,path,status in [("GET","/api/books?limit=999",200),("HEAD","/api/books",200),
                                   ("POST","/api/books",405),("GET","/api/private",404),("GET","/other",404)]:
            conn = http.client.HTTPConnection(origin[7:], timeout=12)
            conn.request(method,path)
            response = conn.getresponse()
            body = response.read()
            assert response.status == status,(body,status,response.status)
            if method == 'GET' and status == 200:
                books = json.loads(body)
                assert books[0]['name'] == ('Field notes' if not run else 'Retained')
                assert books[0]['pages'] == [{'title':'Monday','body':''}]
            if method == 'HEAD':
                assert not body
            conn.close()
    finally:
        child.terminate()
        child.wait(timeout=10)
    with sqlite3.connect("data/books.sqlite") as db:
        db.execute("UPDATE books SET title='Retained'")
"#,
        true,
    );
}

#[test]
fn custom_adapters_fail_closed_before_dispatch() {
    let dir = project();
    fs::write(dir.path().join("infra/http.toml"), CUSTOM).unwrap();
    kit(dir.path(), &["generate"], true);
    python(
        dir.path(),
        r#"
from build.aiv_infra.routes import _contract
from aiv_http import Listener, normalize
from aiv_service import Unavailable
from contextlib import nullcontext
from pathlib import Path
root = Path(".")
seen = []
def adapter(*values): seen.append(values[-1])
try: Listener(_contract,root,{"typo":adapter},assets=None,base="")
except ValueError: pass
else: raise AssertionError
host = Listener(_contract,root,{"assets":adapter},assets=None,base="")
class Pool:
    def lease(self): return nullcontext(lambda req: plan)
good = dict(action="read",size=5,flag=True,key="images/title.json",hash="a"*64,headers=[["a","b"]])
for plan in [None, [], {}, dict(good,action="unknown"), dict(good,size=True),dict(good,size=0),
             dict(good,key="../data"),dict(good,key="/data"), dict(good,hash="short"),
             dict(good,headers=[["a"]]),dict(good,flag=1),dict(good,extra="payload"),{"action":"read"}]:
    try: host.handle(root,Pool(),"GET","/api/path",{},"")
    except Unavailable: pass
    else: raise AssertionError(plan)
assert seen == []
plan = good
host.handle(root,Pool(),"GET","/api/path",{},"")
assert seen == [good]
alias = "/files/" + good['hash']
assert normalize("GET",alias+".png",{},"",_contract) is None
assert normalize("GET",alias+".jpg",{},"",_contract)['path']=="images/"+good['hash']+".jpg"
"#,
        true,
    );
}

#[test]
fn contracts_bind_tickets_and_block_stale_or_damaged_imports() {
    let dir = project();
    let root = dir.path();
    let contract = root.join("infra/http.toml");
    let ticket = || {
        let parsed: serde_json::Value =
            serde_json::from_str(&kit(root, &["ticket", "main.main"], true)).unwrap();
        parsed["base"].as_str().unwrap().to_owned()
    };
    let original = ticket();
    assert!(kit(root, &["inspect", "--json"], true).contains("routes.py"));
    assert!(!root.join("build").exists());
    kit(root, &["generate"], true);
    let valid = fs::read_to_string(&contract).unwrap();
    fs::write(&contract, valid.replace("limit = 20", "limit = 19")).unwrap();
    assert_ne!(original, ticket());
    python(root, "import build.aiv_infra", false);
    kit(root, &["generate"], true);
    fs::write(
        root.join("build/aiv_infra/reads.py"),
        "raise AssertionError()",
    )
    .unwrap();
    python(root, "from build.aiv_infra import reads", false);
    kit(root, &["generate"], true);
    python(root, "from build.aiv_infra import reads", true);
    for invalid in [
        valid.replace("20", "2000"),
        valid.replace("view = \"books\"", "view = \"unknown\""),
        CUSTOM.replace("Positive", "Unsized"),
        CUSTOM.replace("books.sqlite", "../books.sqlite"),
        CUSTOM.replace("flag:Bool", "size:Bool"),
        CUSTOM.replace("/api/images", "/elsewhere"),
        CUSTOM.replace("stateless = [\"read\"]", "absent = [\"phantom\"]"),
        CUSTOM.replace("stateless = [\"read\"]", "absent = [\"read\"]"),
        format!("{CUSTOM}\n[plans.other]\nread = ''\n"),
    ] {
        fs::write(&contract, invalid).unwrap();
        assert!(kit(root, &["check", "--json"], false).contains("I004"));
    }
    fs::write(root.join("infra/typo.toml"), "").unwrap();
    assert!(kit(root, &["generate"], false).contains("I000"));
}

#[test]
fn refused_destination_preserves_worker_and_user_files() {
    let dir = project();
    let root = dir.path();
    kit(root, &["generate"], true);
    let other = root.join("build/aiv_infra/private.txt");
    let old = root.join("build/main.escript");
    fs::write(&other, "mine").unwrap();
    fs::write(&old, "original").unwrap();
    assert!(kit(root, &["build"], false).contains("B003"));
    assert_eq!(fs::read_to_string(&other).unwrap(), "mine");
    assert_eq!(fs::read_to_string(&old).unwrap(), "original");
    #[cfg(unix)]
    {
        fs::remove_file(&other).unwrap();
        std::os::unix::fs::symlink(&old, root.join("infra/maps.toml")).unwrap();
        assert!(kit(root, &["generate"], false).contains("I000"));
    }
}
