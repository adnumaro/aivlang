# /// script
# requires-python = ">=3.11"
# dependencies = ["markdown-it-py==4.4.0", "beautifulsoup4==4.15.0"]
# ///
"""Build the local guide with uv run docs/research/portal/build.py."""
import base64
import json
import os
import re
from html import escape
import argparse
import time
import sys
import subprocess
sys.dont_write_bytecode = True
from edition import Edition, DEST, LOG, PROJECT, atomic, assets, snapshot, acceptance, fingerprint
from embedded import anchor, alerts, archive, inline_json, ledger, summary
from pathlib import Path
from urllib.parse import unquote, urlsplit

from bs4 import BeautifulSoup
from markdown_it import MarkdownIt

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
md = MarkdownIt("commonmark", {"html": False}).enable("table")
# Chapter IDs match the English Markdown file names.
groups = [
    ("Project", [
        ("handoff", "Project handoff", "Current reference"),
        ("principles", "Design principles", "Admission criteria"),
        ("diagrams", "Architecture diagrams", "Current and proposed"),
        ("history", "Aiv history", "Prior work"),
        ("changelog", "Changes and tests", "Verification log"),
    ]),
    ("Product", [
        ("product", "Overview", "Vision"),
        ("specification", "Natural language specs", "Proposed design"),
        ("scenario", "Publish a chapter", "Local experiment"),
        ("use-cases", "Use cases", "Proposed design"),
        ("roadmap", "Roadmap", "Proposed milestones"),
        ("decisions", "Design decisions", "Decision log"),
    ]),
    ("Language", [
        ("status", "Current capabilities", "Aiv {version}"),
        ("topics", "Compose a lesson", "Kit · dev.11"),
        ("equations", "Equations and properties", "Edition 3 · dev.11"),
        ("language", "Architecture and syntax", "Current and proposed"),
        ("errors", "Errors and edge cases", "Proposed design"),
        ("observability", "Observability", "Proposed design"),
        ("proposal", "Outcome contracts", "Proposed design"),
        ("kit", "Getting started", "Aiv {version}"),
    ]),
    ("Development", [
        ("implementation", "Compiler and AI", "Proposed design"),
        ("results", "Lab", "Local experiments"),
        ("luna", "Low-effort delivery", "Luna · dev.8"),
        ("infra", "Typed infrastructure", "Kit · dev.7"),
        ("service", "Backend and recovery", "Runtime trial · dev.6"),
        ("teaching", "Learning Aiv", "Agent trials · dev.5"),
        ("native", "Native compilation", "Execution · dev.5"),
        ("delivery", "Cost and correctness", "Baseline · dev.4"),
        ("benchmarks", "Language benchmarks", "Baseline · dev.3"),
        ("evaluation", "Aiv vs. Gleam", "Historical pilot"),
        ("measurements", "0.1.0 measurements", "Technical archive"),
    ]),
    ("Research archive", [
        ("README", "Original synthesis", "Historical research"),
        ("functional", "Domain and functions", "Historical research"),
        ("data", "Data and coordination", "Historical research"),
        ("systems", "Operating systems", "Historical research"),
        ("interaction", "Mobile, games and XR", "Historical research"),
        ("science", "Science and robotics", "Historical research"),
        ("prior-art", "Prior work", "Historical research"),
        ("folders", "Directory structure", "Historical experiment"),
        ("name", "Name and identity", "Archive"),
        ("precursor", "Gleam prototype", "Historical archive"),
        ("early_effects", "Early effect design", "Historical archive"),
    ]),
    ("Appendices", [
        ("archive", "Source and evidence", "Embedded files"),
    ]),
]
sources = dict(precursor="precursor/README.md",
               early_effects="precursor/EFFECTS.md", kit="../../README.md", measurements="../status-0.1.0.md",
               folders="../architecture-by-goal.md", name="../naming/README.md")
pages = [(key, title, status, group, sources.get(key, key+".md"))
         for group, items in groups for key, title, status in items]
paths = {(ROOT/path).resolve(): key for key, _, _, _, path in pages}
if set(ROOT.glob('*.md')) - paths.keys():
    raise ValueError("Markdown chapters are missing from the index")
if len(paths) != len(pages):
    raise ValueError("Duplicate chapters")


def html(s):
    return BeautifulSoup(s, "html.parser")


def read(name):
    return (HERE/name).read_text(encoding="utf-8")


def data(name):
    return json.loads((ROOT/"lab"/name).read_text(encoding="utf-8"))


def id_text(s):
    return re.sub(r"[^\w -]", "", s.lower()).replace(" ", "-")


def data_for_page():
    ctx = [[r["auxiliary_modules"], r["authorized_functions"], r["context_json"],
            r["context_latency"]["median_ms"]] for r in data("context.json")["results"]]
    return {"pilot": data("pilot/results.json"), "protocols": data("protocols.json"), "sizes": ctx, "acceptance": data("acceptance.json")}


def link_to(key, a, direction):
    return f'<a href="#{key}"><small>{direction}</small><span>{a}</span></a>'


def menu_items(ed):
    nav = []
    for group, items in groups:
        nav.append(f'<section><h2>{group}</h2>')
        for key, name, _ in items:
            badge = {'scenario': '<i class="play" aria-hidden="true">▷</i>',
                     'handoff': f'<i>{escape(ed.version)}</i>'}.get(key, "")
            nav.append(f'<a href="#{key}">{name}{badge}</a>')
        nav.append('</section>')
    return '\n'.join(nav)


def compile_pages(ed):
    docs, anchors = {}, {}
    for key, label, status, group, path in pages:
        doc = html(md.render((ROOT/path).read_text(encoding='utf-8')))
        if len(doc.select("h1")) != 1:
            raise ValueError(f"{path} needs exactly one h1")
        docs[key] = doc
        heads = doc.select("h2")
        for i, h in enumerate(heads, 1):
            h["id"] = f'{key}-{i}'
            anchors[(key, id_text(h.get_text()))] = h['id']
    out = []
    for index, (key, label, status, group, path) in enumerate(pages):
        doc = docs[key]
        status = status.format(version=escape(ed.version))
        for a in doc.select("a[href]"):
            href = a['href']
            url = urlsplit(href)
            if url.scheme in ('http','https'):
                a['rel'] = 'noopener noreferrer'
                a['target'] = '_blank'
                continue
            if url.scheme or url.netloc:
                raise ValueError(href)
            resolved = ((ROOT/path).parent/unquote(url.path)).resolve() if url.path else (ROOT/path).resolve()
            if resolved != DEST and not resolved.exists():
                ed.warnings.append(f"Check the link from {path} to {href}.")
                a['href'] = '#changelog'
                continue
            if resolved == DEST:
                a['href'] = '#' + (unquote(url.fragment) or 'handoff')
            elif resolved in paths:
                target = paths[resolved]
                a['href'] = '#' + (anchors[(target, unquote(url.fragment))] if url.fragment else target)
            else:
                a['href'] = '#'+anchor(resolved)
        for table in doc.select('table'):
            columns = [th.get_text(" ", strip=True) for th in table.select("thead th")]
            if len(columns) <= 4 and max(len(c.get_text()) for c in table.select('td')) > 30:
                table['class'] = 'stack'
                for tr in table.select('tbody tr'):
                    for title, cell in zip(columns, tr.select('td')):
                        cell['data-label'] = title
            table.wrap(doc.new_tag('div', attrs={'class':'table','tabindex':'0','role':'region','aria-label':'Scrollable table'}))
        for pre in doc.select('pre'):
            code = pre.find('code')
            syntax = code.get('class', ['language-text'])[0].removeprefix('language-')
            title = {'gleam':f'Aiv · {ed.version}','sh':'Terminal','text':'Text','toml':'TOML','json':'JSON'}.get(syntax,syntax)
            if key != 'language' and title.startswith('Aiv'):
                title = 'Code'
            if key == 'language' and syntax == 'text' and 'examples/' not in code.get_text():
                title = 'Proposed syntax'
            shell = doc.new_tag('div', attrs={'class':'snippet'})
            pre.wrap(shell)
            pre.insert_before(html(f'<div class="codehead">{escape(title)}<button class="copy js">Copy</button></div>'))
        if key == 'language':
            sample = ROOT/'../../examples/intent'
            for language, file in [('gleam','src/narrative/publish.aivl'), ('toml','aiv.toml')]:
                if (not (sample/file).is_file() or doc.select_one('code.language-'+language).get_text().strip() != (sample/file).read_text().strip()):
                    ed.warnings.append(f"Review the language example in {file}.")
        first = doc.h1.find_next_sibling()
        first['class'] = 'intro'
        heads = doc.select("h2")
        toc = []
        for h in heads:
            toc.append(f'<a href="#{h["id"]}">{escape(h.get_text())}</a>')
            h.append(html(f'<a class="anchor" aria-label="Link to section" href="#{h["id"]}">§</a>'))
        if key == 'handoff':
            first.insert_after(html(summary(ed)))
        if key == 'changelog':
            heads[0].find_next_sibling("p").insert_after(html(ledger(ed)))
        if key == 'archive':
            doc.append(html(archive(ed)))
        if key == 'principles':
            if len(doc.select("table")[0].select("tbody tr")) != 8:
                raise ValueError("Update the interactive review when changing the admission questions")
            doc.append(html(read("review.html")))
            first.insert_after(html('<div class="routes"><a class="primary" href="#review">Evaluate a feature →</a><a href="#principles-4">See all eight questions</a></div>'))
        if key == 'diagrams':
            figures = read("diagrams.html").split("<!--next-->")
            if len(figures) != 8:
                raise ValueError("Missing diagrams in diagrams.html")
            for idx, figure in enumerate(figures, 1):
                tag = doc.find("p", string="{{diagram"+str(idx)+"}}")
                if tag is None:
                    raise ValueError("Missing placeholder for diagram "+str(idx))
                tag.replace_with(html(figure))
        if key in ('early_effects','precursor'):
            first.insert_after(html('<div class="note">Historical prototype. References to the current implementation in this chapter describe the earlier Gleam project. See <a href="#handoff">current status</a>.</div>'))
        if key == 'product':
            first.insert_after(html(read('home.html').replace('{{version}}', escape(ed.version))))
        if key == 'specification':
            heads[0].find_next_sibling("blockquote").insert_after(html(read('choice.html')))
        if key == 'observability':
            heads[1].find_next_sibling("p").insert_after(html(read('trace.html')))
        if key == 'status':
            heads[1].insert_after(html(read('compiler.html')))
        if key == 'scenario':
            first.insert_after(html(read('explore.html')))
            heads[1].find_next_sibling('div', class_='table').insert_after(html(read('defects.html')))
        if key == 'benchmarks':
            first.insert_after(html(read('benchmarks.html')))
        if key == 'delivery':
            first.insert_after(html(read('delivery.html')))
        if key in ('teaching','native','service','infra','luna','topics'):
            first.insert_after(html(read(key+'.html')))
        if key == 'evaluation':
            heads[0].find_next_sibling("div", class_="table").insert_after(html(read("pilot.html")))
        if key == 'proposal':
            heads[1].insert_before(html(read('protocol.html')))
        if key == 'results':
            heads[1].find_next_sibling("p").insert_after(html(read('context.html')))
        if key == 'roadmap':
            roadmap = ('0.1.0', '0.2', '0.3', '0.4', '0.5', '0.6', '1.0')
            first.insert_after(html('<div class="milestones">' + ''.join(
                f'<a href="#roadmap-{i+1}">{v}</a>' for i,v in enumerate(roadmap)) + '</div>'))
        if group == "Research archive" and key not in ("README", "early_effects", "precursor"):
            doc.h1.insert_before(html('<div class="note">Historical evidence. See <a href="#handoff">current work</a> and <a href="#evaluation">the pilot</a> for later decisions.</div>'))
        if key == 'README':
            doc.h1.string = 'What can the compiler decide?'
            doc.h1.insert_before(html('<div class="note">Original study. The <a href="#product">product vision</a> and <a href="#roadmap">roadmap</a> describe the move towards autonomous development.</div>'))
        for a in doc.select('a[href^="lab/"]'):
            a['href'] = '#'+anchor(ROOT/a['href'])
        before = link_to(*pages[index-1][:2], '← Previous') if index else '<span></span>'
        after = link_to(*pages[(index+1)%len(pages)][:2], 'Next →' if index+1<len(pages) else 'Back to top ↑')
        sections = '<details class="contents"><summary>On this page</summary><div>'+''.join(toc)+'</div></details>' if toc else ''
        out.append(f'''<article id="{key}" data-label="{label}" data-group="{group}" tabindex="-1">
        <header class="trail"><span>{group} <i>/</i> {label}</span>{sections}</header>
        <div class="edition"><span>{status}</span></div>{doc}
        <div class="original"><a href="#{anchor((ROOT/path).resolve())}">Embedded Markdown source</a><button type="button" class="js print">Print chapter</button></div>
        <footer>{before}{after}</footer></article>''')
    return '\n'.join(out)


def render(ed):
    body = compile_pages(ed)
    template = read("base.html")
    parts = {
        'css': '\n'.join(read(name+'.css') for name in ('style','diagrams','review','guide','benchmarks')),
        'menu': menu_items(ed), 'body': body, 'warn':alerts(ed),
        'src': '\n'.join(read(name+'.js') for name in ('app','diagrams','review','guide','benchmarks','delivery','trials')),
        'version': escape(ed.version), 'review': escape(ed.track['review_date']),
        'benchdata': inline_json({name: json.loads(ed.files[PROJECT / 'bench' / (name+'.json')])
                                  for name in ('results', 'mutations', 'workflow/results', 'workflow/speed', 'workflow/indexed',
                                               'agents/results', 'durable/results', 'runs/dev4/speed',
                                               'onboarding/results','native/results','native_validation/witness',
                                               'runs/dev6/paired','runs/dev6/recovery','runs/dev6/native',
                                               'runs/dev6/speed','runs/dev6/indexed','runs/dev6/results',
                                               'runs/dev7/paired','runs/dev7/recovery','runs/dev7/native',
                                               'runs/dev7/speed','runs/dev7/indexed','runs/dev7/results',
                                               'rooms/results','rooms/boundary','luna/results','topics/results',
                                               'inputs/results','layout/results')}),
        'lab': inline_json(data_for_page()), 'summary': inline_json(ed.info(pages), 2)
    }
    # Only expand the outer template. Embedded source files keep literal placeholders.
    page = re.sub(r'\{\{(\w+)\}\}', lambda m: parts[m.group(1)], template)
    parsed = html(page)
    ids = [tag['id'] for tag in parsed.select('[id]')]
    unique = set(ids)
    if len(unique) != len(ids):
        raise ValueError("Duplicate IDs")
    for a in parsed.select("a[href]"):
        link = a['href']
        if link.startswith("#") and link[1:] not in unique:
            raise ValueError(f"Unknown navigation target: {link}")
        if not link.startswith(('#','https:','http:')):
            raise ValueError(f"Unresolved local document link: {link}")
    for tag in parsed.select('[src]'):
        if not tag['src'].startswith('data:image/png;base64,'):
            raise ValueError("Rendering the guide requires an external resource")
    for item in parsed.select("details[data-path]"):
        source = (PROJECT / item['data-path']).resolve()
        image = item.find("img")
        copy = base64.b64decode(image["src"].split(",", 1)[1]) if image else item.code.get_text().encode()
        if not image and item.code.get("data-encoding") == "base64":
            copy = base64.b64decode(copy, validate=True)
        if ed.files.get(source) != copy:
            raise ValueError(f"Embedded file {source.name} differs from its source")
    for key in ed.track["reading_order"]:
        if key not in unique:
            raise ValueError(f"Broken reading route: {key}")
    if len(parsed.select("details[data-path]")) != len(ed.files):
        raise ValueError("Incomplete file inventory")
    return page.encode()


def update(args):
    ed = Edition()
    before = dict(ed.files)
    if args.record:
        ed.record(os.environ.get("SUMMARY"),os.environ.get("IMPACT"))
    if args.check:
        acceptance()
    # Documentation-only changes must not count towards future code reviews.
    # Maintain their baseline independently of historical entries.
    if not ed.warnings and ed.log.get("chapters") != ed.chapters:
        ed.log["chapters"] = ed.chapters
        ed.files[LOG] = (json.dumps(ed.log, ensure_ascii=False, indent=2)+"\n").encode()
    body = render(ed)
    if snapshot() != before:
        raise ValueError("Inputs changed during generation. Try again.")
    # A fresh checkout contains the fingerprint and inputs. If a standalone
    # copy is present, also require an exact byte match.
    digest_file = DEST.with_suffix(".sha256")
    digest = (fingerprint(body) + "  Aiv.html\n").encode()
    if args.check and (not digest_file.is_file() or digest_file.read_bytes() != digest
                       or (DEST.exists() and DEST.read_bytes() != body) or ed.files.get(LOG) != before.get(LOG)):
        ed.warnings.append("The guide differs from its sources. Run just docs.")
    if ed.warnings:
        print("\n".join(ed.warnings), file=sys.stderr)
        if ed.drift:
            print("Review", ', '.join(ed.drift), file=sys.stderr)
        if args.check or args.record:
            raise ValueError("The guide is out of sync or unverified.")
    if not args.check:
        if not ed.warnings and ed.files.get(LOG) != before.get(LOG):
            atomic(LOG, ed.files[LOG])
        atomic(DEST, body)
        if not ed.warnings:
            atomic(digest_file, digest)
    print(f"Aiv.html · {len(pages)} chapters · {len(ed.files)} embedded files · "
          f"revision {ed.digest[:12]} · {len(body)} bytes", flush=True)


def watch(args):
    previous = None
    while True:
        try:
            current = {}
            for path in assets():
                stat = path.stat()
                current[path] = (stat.st_mtime_ns, stat.st_size, stat.st_ino)
            if previous != current:
                # Reload modules to pick up changes to the generator itself.
                subprocess.run([sys.executable, "-B", str(HERE/"build.py")], check=True)
                previous = current
        except (OSError,ValueError,KeyError,subprocess.CalledProcessError) as err:
            print(f"Guide update failed · {err}", file=sys.stderr, flush=True)
            previous = None
            time.sleep(2)
        time.sleep(4)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Verify without writing")
    mode.add_argument("--record", action="store_true", help="Test and record a revision")
    mode.add_argument("--watch", action="store_true", help="Regenerate on save")
    args = parser.parse_args()
    try:
        watch(args) if args.watch else update(args)
    except KeyboardInterrupt:
        pass
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as err:
        sys.exit(f"Aiv guide · {err}")
