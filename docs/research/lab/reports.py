"""Boundary test for Aiv 0.1.0 using synthetic reports without invoking PETSc."""
import json
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

CLI = Path(os.environ.get("AIVK", Path(__file__).resolve().parents[3] / "bin/aivk"))
MANIFEST = '''entry = "main"
[modules.main]
imports = ["quality", "aiv/console"]
calls = ["quality.assess", "quality.publish"]
grants = ["Print"]
exports = ["main"]
[modules.quality]
exports = ["assess", "publish"]
'''
TYPES = '''pub type Report {
  RelativeTolerance
  IterationsExhausted
  PreconditionerOnly
}
pub opaque type Accepted {
  Accepted(Report)
}
pub pure assess(report: Report) -> Result(Accepted, Nil) {
  case report {
    RelativeTolerance -> Ok(Accepted(report))
    IterationsExhausted -> Error(Nil)
    PreconditionerOnly -> CHECK_LAST
  }
}
pub pure publish(_report: PAYLOAD) -> String { "published" }
'''
MAIN = '''import quality
import aiv/console
pub command main() -> Nil ! {Print} {
  console.println(submit(quality.RelativeTolerance))
  console.println(submit(quality.IterationsExhausted))
  console.println(submit(quality.PreconditionerOnly))
}
pure submit(report: quality.Report) -> String {
  BODY
}
'''
VET = '''case quality.assess(report) {
    Ok(ok) -> quality.publish(ok)
    Error(Nil) -> "withheld"
  }'''


def probe(payload, body, allow_last):
    with TemporaryDirectory() as work:
        root = Path(work)
        (root / "src").mkdir()
        (root / "aiv.toml").write_text(MANIFEST)
        rule = "Ok(Accepted(report))" if allow_last else "Error(Nil)"
        (root / "src/quality.aivl").write_text(TYPES.replace("CHECK_LAST", rule).replace("PAYLOAD", payload))
        (root / "src/main.aivl").write_text(MAIN.replace("BODY", body))
        p = subprocess.run([CLI, "check", root, "--json"], text=True, capture_output=True)
        if p.returncode:
            report = json.loads(p.stderr)
            if report["file"] != "src/main.aivl":
                raise ValueError(report)
            return report
        return subprocess.check_output([CLI, "run", root], text=True).splitlines()


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O")
    raw = "quality.publish(report)"
    out = {
        "raw": probe("Report", raw, False),
        "skip_rule": probe("Accepted", raw, False),
        "forge": probe("Accepted", "quality.publish(quality.Accepted(report))", False),
        "correct_rule": probe("Accepted", VET, False),
        "wrong_rule": probe("Accepted", VET, True),
    }
    assert out["raw"] == ["published"] * 3
    assert out["skip_rule"]["code"] == out["forge"]["code"] == "T001"
    assert out["correct_rule"] == ["published", "withheld", "withheld"]
    assert out["wrong_rule"] == ["published", "withheld", "published"]
    print(json.dumps(out, ensure_ascii=False, indent=2))
