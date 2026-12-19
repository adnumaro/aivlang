# Aiv 0.1.0 · Status and proposal for 0.2

Verified locally on December 19, 2026. The roadmap is a proposal. The language does not yet support the resource-specific permission syntax shown here.

## What works today

The [Rust compiler](../Cargo.toml) depends on a pinned revision of Gleam 1.19.2. Aiv recognizes its own effect syntax, delegates type checking to Gleam and checks the policy against the typed syntax tree before generating Erlang. The [packager](../src/runtime.rs) produces an `.escript` file that runs with Erlang/OTP.

| Area | Available checks | Current limit |
| --- | --- | --- |
| [Architecture](../src/project.rs) | Declared modules, acyclic dependencies, public functions, cross-module calls and direct grants | Omitting `calls` allows public functions from all permitted imports. Aiv trusts `aiv.toml` |
| [Effects](../src/effects.rs) | `Read`, `Write`, `Print`, `Clock` and `Abort`. Propagation through direct calls, including recursion | Analysis rejects dynamic calls and closures it cannot verify |
| [Resources](../runtime/aiv_rt.erl) | Console, clock and string key-value pairs | Process-private state without persistence, transactions or resource isolation |
| [Agent tools](../src/context.rs) | Signatures, effects and permitted operations per module, in text or JSON | `context` and `inspect` require the whole project to pass verification |

**Test results.** With dependencies already available, `cargo test --locked --offline` ran 7 unit tests, 20 [CLI tests](../tests/cli.rs) and 3 [BEAM execution tests](../tests/beam.rs). All 30 passed.

## What the publishing example protects

[The manifest](../examples/chapters/aiv.toml) grants `main` only `Print`. It allows `main` to call `narrative/publish.run`. The contract for `main` includes `Read` and `Write` because publishing can have both effects. The publishing module has direct permission to access the store.

We ran additional tests on temporary copies or against the examples in read-only mode.

| Change | Result in 0.1.0 |
| --- | --- |
| Run [chapters](../examples/chapters) with two consecutive attempts | Publishes on the first attempt and detects the duplicate in the same process |
| Write through a helper from a [query](../examples/rejected/src/main.aivl) | `E201` with the path `main.main → main.remember → aiv/store.put` |
| Add an import of `aiv/store` and a call to `store.put` in `main` | `A002` for a forbidden import |
| Allow that import in the manifest without granting `Write` | `E301` for a missing direct grant |
| Also grant `main` the `Write` permission in the local manifest | Passes. The policy needs protection outside the code the agent edits |
| In `narrative/publish`, change the target of `store.put` to the key `"membership:42"` | Passes. The compiler sees strings and the same `Write` grant |

## How much context the example needs

We counted each file separately, including comments, with `tiktoken` 0.14.0 and `o200k_base`. The manifest and three source files in the original Spanish revision totaled **472 tokens**. For a local edit, the agent can receive the file being edited along with the output of `aivk context` for its module.

| Module | File alone | File and text context | File and JSON context | JSON reduction from 472 |
| --- | ---: | ---: | ---: | ---: |
| `main` | 111 | 196 | 218 | 53.8% |
| `narrative/chapter` | 86 | 143 | 167 | 64.6% |
| `narrative/publish` | 166 | 341 | 388 | 17.8% |

This measures input size for a small application. The summary omits function bodies and some details about external types. A task may require additional reads. We still need to compare success rates and total task costs with Gleam.

To measure the current example, run this script from the Aivlang root with a built binary and `tiktoken` 0.14.0 in the Python environment. The translated example has 352 source tokens and 109 manifest tokens, **461 tokens** overall. The English rerun produced these counts.

| Module | File alone | File and text context | File and JSON context | JSON reduction from 461 |
| --- | ---: | ---: | ---: | ---: |
| `main` | 111 | 194 | 218 | 52.7% |
| `narrative/chapter` | 82 | 137 | 163 | 64.6% |
| `narrative/publish` | 159 | 332 | 381 | 17.4% |

The language of comments and literals changed. This comparison does not imply a compiler optimization.

```python
from pathlib import Path
import subprocess
import tiktoken

encoding = tiktoken.get_encoding("o200k_base")
app = Path("examples/chapters")
files = sorted((app / "src").rglob("*.aivl"))

def tokens(s):
    return len(encoding.encode(s))

print("Total", sum(tokens(p.read_text()) for p in [app / "aiv.toml", *files]))
for path in files:
    name = str(path.relative_to(app / "src").with_suffix(""))
    size = tokens(path.read_text())
    for flags in ([], ["--json"]):
        output = subprocess.check_output(
            ["./bin/aivk", "context", name, str(app), *flags]
        ).decode()
        print(name, flags, size, size + tokens(output))
```

## Proposed next milestone

**Aiv 0.2 should restrict which resources a module may modify and who can extend that authority.** Keep Gleam as a dependency while these rules can be checked on the typed syntax tree.

1. **Approved policy.** Compare the effective policy against a baseline from a trusted revision. Detect changes that add permissions, modules or calls, including the removal of `calls` when that broadens access. Formatting changes alone should pass.
2. **Typed resources.** Distinguish `Write<Chapter>` from `Write<Membership>`. Bind the key type to the resource and separate key namespaces in the store. A helper, alias or program-selected string should never redirect a write to another resource. Also test the valid case of publishing through the service without giving `main` direct store access.
3. **Support during edits.** Make the policy and any verifiable signatures available even when a different module fails. Identify missing information and mark stale data clearly.
4. **Evaluation from the first change.** Solve equivalent tasks in Gleam and Aiv with the same model, budget and functional criteria. Track input and output tokens, additional reads, elapsed time, retries, first-attempt successes and undetected architecture violations. Record failed tasks.

Next, measure the cost of supporting higher-order functions with effects and captures. Plan separate milestones for single-use permissions, transactional persistence, typed actors and Rust interoperability. The operation must check user authorization and revision freshness at runtime.
