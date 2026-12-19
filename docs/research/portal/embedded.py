"""Self-contained project status, release history and source browser."""
from __future__ import annotations

import base64
import hashlib
import json
import re
from collections import defaultdict
from html import escape as esc

from edition import BENCH, GLEAM, HERE, PROJECT, ROOT, CORE, key


def group(p):
    rel = key(p)
    if p.is_relative_to(CORE):
        return "core"
    if p.is_relative_to(BENCH):
        return "bench"
    if p.is_relative_to(GLEAM):
        return "gleam"
    if p.is_relative_to(HERE):
        return "portal"
    if p.suffix == ".png":
        return "screenshots"
    if p.is_relative_to(ROOT / "lab"):
        return "lab"
    if p.suffix == ".md" and p.name != 'AGENTS.md':
        return "chapters"
    if p.is_relative_to(PROJECT / "docs/experiments"):
        return "lab"
    if rel.split('/')[0] in ('src','tests','runtime','examples','stdlib'):
        return rel.split('/')[0]
    return "project"


GROUPS = {"project":"Project and change control", "src":"Rust compiler",
          "runtime":"Runtime", "examples":"Aiv applications",
          "tests":"Compiler tests", "stdlib":"Library",
          "lab":"Experiments and raw data", "gleam":"Earlier Gleam prototype",
          "chapters":"Chapter sources", "portal":"Guide generator",
          "screenshots":"Name search screenshots", "bench":"Comparative trials",
          "core":"Aiv core · compiler, runtime support and fixtures"}


def anchor(path):
    if path.is_dir():
        return 'group-'+group(path)
    if path.is_relative_to(CORE):
        return 'core-'+hashlib.sha256(key(path).encode()).hexdigest()[:20]
    return 'source-'+re.sub('[^a-zA-Z0-9_-]+', '-', key(path)).strip('-')


def archive(ed):
    buckets = defaultdict(list)
    for p in ed.files:
        buckets[group(p)].append(p)
    chunks = [f'<div class="archivebar js"><label for="locate">Search by path across {len(ed.files)} files</label>'
              '<input type="search" id="locate" placeholder="Try effects.rs, compiler, tests or .aivl…">'
              '<span id="matches" role="status"></span></div>']
    for code, label in GROUPS.items():
        bucket = buckets[code]
        if not bucket:
            continue
        chunks.append(f'<section class="files" id="group-{code}"><h2>{label} <small>{len(bucket)}</small></h2>')
        for p in sorted(bucket, key=key):
            path = esc(key(p))
            blob = ed.files[p]
            if p.suffix == '.png':
                data = base64.b64encode(blob).decode()
                content = f'<img alt="Historical search · {path}" src="data:image/png;base64,{data}" loading="lazy">'
            else:
                try:
                    text = blob.decode("utf8")
                except UnicodeDecodeError:
                    text = None
                binary = text is None or "\r" in text or "\x00" in text
                text = base64.b64encode(blob).decode() if binary else esc(text, quote=False)
                encoding = ' data-encoding="base64"' if binary else ''
                title = 'Original bytes · Base64' if binary else 'Embedded copy'
                content = (f'<div class="snippet"><div class="codehead">{title}'
                           '<button class="copy js">Copy</button></div>'
                           f'<pre tabindex="0"><code{encoding}>{text}</code></pre></div>')
            chunks.append(f'<details id="{anchor(p)}" data-path="{path}"><summary>{path}</summary>{content}</details>')
        chunks.append("</section>")
    return '\n'.join(chunks)


def test_label(record):
    counts = record.get("test_counts")
    if counts:
        extra = f" + {counts['transitions']} transition" if "transitions" in counts else ""
        return f"{counts['kit']} Kit + {counts['parser']} Aiv parser{extra} + {counts['inherited']:,} inherited"
    return f"{len(record['tests']):,} workspace tests"


def summary(ed):
    flags = ed.track
    entries = ed.entries
    last = entries[-1] if entries else None
    status = 'Checks pending' if ed.warnings else 'Local checks passed'
    title = f'Aiv {esc(ed.version)} · {status}'
    rows = [('Delivered','status'), ('In progress','roadmap'), ('Next','delivery')]
    text = ''.join(f'<a href="#{ref}"><span>{name}</span><div>{esc(flags[name.lower().replace(" ","_")])}</div></a>'
                   for name,ref in rows)
    limits = ''.join('<li>'+esc(s)+'</li>' for s in flags['limits'])
    checked = (f'Last check · {esc(last["date"])} · {test_label(last)} · '
               f'<a href="#changelog">{last["revision"][:12]}</a>') if last else 'No verified entry'
    return f'''<section class="handover">
<div class="cap">{title}</div><div class="project-summary">{text}</div>
<div class="revision">{checked}</div>
<div class="handover-buttons js"><button id="copy-state">Copy agent briefing</button>
<a href="#changelog">View change history →</a></div>
<details id="machine"><summary>Machine-readable project status</summary><pre><code id="state-text"></code></pre></details>
</section>
<h3>Open issues</h3><ul>{limits}</ul><p>{esc(flags["open_question"])}</p>
<p><strong>Next acceptance check.</strong> {esc(flags["exit_test"])}</p>'''


def alerts(ed):
    if not ed.warnings:
        return ''
    text = ' '.join(map(esc,ed.warnings))
    return f'<div class="drift" role="status">{text} <a href="#changelog">Review changes</a>.</div>'


def differences(ed, changes):
    rows = []
    for path, state in changes.items():
        p = (PROJECT/path).resolve()
        target = f'<a href="#{anchor(p)}">{esc(path)}</a>' if p in ed.files else esc(path)
        rows.append(f'<li>{target} · {esc(state)}</li>')
    return '<ul class="change-list">'+''.join(rows)+'</ul>'


def ledger(ed):
    chunks = []
    if ed.drift:
        chunks.append('<div class="drift"><strong>Pending changes</strong>'+differences(ed,ed.drift)+'</div>')
    for h in reversed(ed.entries):
        tests = ''.join(f'<li>{esc(t)}</li>' for t in h["tests"])
        chapters = ''.join('<li>'+esc(t)+'</li>' for t in h['chapters'])
        changes = differences(ed,h['changes'])
        chunks.append(f'''<section class="entry" id="release-{int(h["id"])}">
<div class="cap">Entry {h['id']:02} · Aiv {esc(h["version"])} · {esc(h["date"])}</div>
<h3>{esc(h["summary"])}</h3>
<p>{esc(h["impact"])}</p>
<p><b>Next step at the time.</b> {esc(h["next"])}</p>
<details><summary>{test_label(h)} passed</summary>
<p>Command · <code>{esc(h.get("test_command", "cargo test --locked"))}</code>. Additional checks · {esc(h["acceptance"])}.</p>
<ol>{tests}</ol></details>
<details><summary>Revision and affected files</summary>
<p>Inventory digest · <code>{esc(h["revision"])}</code></p>{changes}
<p>Chapters updated for this entry</p><ul>{chapters}</ul></details></section>''')
    return '\n'.join(chunks)


def inline_json(data, indent=None):
    return json.dumps(data, ensure_ascii=False, indent=indent).replace('<',r'\u003c')
