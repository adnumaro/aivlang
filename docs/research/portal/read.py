"""Read a briefing, one chapter or one embedded text file from the local Aiv guide."""

import argparse
import base64
import json
import sys
from html.parser import HTMLParser
from pathlib import Path

GUIDE = Path(__file__).resolve().parents[1] / "Aiv.html"


def brief(state):
    status = state["project_status"]
    last = state["last_check"]
    version, revision = state["source_version"], state["revision"]
    pending = (state["pending_review"] or state["pending_files"]
               or last.get("revision") != revision or last.get("version") != version
               or status["version"] != version)
    print(f"Aiv {version} · {revision} · {'CHECKS PENDING' if pending else 'local checks passed'}")
    if last:
        counts = state.get("test_counts")
        extra = f" + {counts['transitions']} transition" if counts and "transitions" in counts else ""
        result = (f"{counts['kit']} Kit + {counts['parser']} Aiv parser{extra} + {counts['inherited']} inherited"
                  if counts else f"{state['tests_passed_at_revision']} workspace tests")
        print(f"Last check · {last['date']} · {last['revision'][:12]} · {result}")
    for warning in state["pending_review"]:
        print(warning)
    if state["pending_files"]:
        print(f"{len(state['pending_files'])} pending files. See changelog for details.")
    for key, label in (("goal", "Goal"), ("delivered", "Delivered"), ("in_progress", "In progress"),
                       ("next", "Next"), ("exit_test", "Acceptance check")):
        print(f"{label} · {status[key]}")
    print("Limits")
    for limit in status["limits"]:
        print(f"- {limit}")
    print("From the project root, run python3 docs/research/portal/read.py with --list,"
          " a chapter ID such as status, or --file src/effects.rs.")
    print("Run just docs-check to compare this snapshot with the working tree.")


class Extract(HTMLParser):
    """Stop parsing once the requested guide element is complete."""

    def __init__(self, tag, key, value):
        super().__init__()
        self.tag, self.key, self.value = tag, key, value
        self.active = self.done = self.pre = self.found_text = False
        self.ignore = None
        self.binary = False
        self.parts = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if not self.active:
            self.active = tag == self.tag and attrs.get(self.key) == self.value
            return
        if self.ignore:
            return
        if tag == "code" and attrs.get("data-encoding") == "base64":
            self.binary = True
        if tag == "pre":
            self.pre = self.found_text = True
        if self.tag != "article":
            return
        classes = attrs.get("class", "").split()
        if tag in {"header", "footer", "button", "details"} or set(classes) & {
            "anchor", "original", "codehead", "routes", "js", "milestones"
        }:
            self.ignore = tag
        elif tag in {"h1", "h2", "h3", "h4"}:
            self.parts.append("\n" + "#" * int(tag[1]) + " ")
        elif tag == "li":
            self.parts.append("- ")
        elif tag in {"td", "th"}:
            self.parts.append("| ")
        elif tag == "pre":
            self.parts.append("```\n")

    def handle_endtag(self, tag):
        if not self.active:
            return
        if self.ignore:
            if self.ignore == tag:
                self.ignore = None
            return
        if tag == self.tag:
            self.active, self.done = False, True
        elif tag == "pre":
            self.pre = False
            if self.tag == "article":
                self.parts.append("```\n")
        elif self.tag != "article":
            return
        elif tag in {"h1", "h2", "h3", "h4", "p", "li", "tr", "div", "figcaption", "br"}:
            self.parts.append("\n")
        elif tag in {"td", "th", "span", "b", "small", "i"}:
            self.parts.append(" ")

    def handle_data(self, text):
        if self.active and not self.ignore:
            if self.pre or self.tag == "script":
                self.parts.append(text)
            elif self.tag == "article" and (text.strip() or text == " "):
                self.parts.append(text)

    def read(self):
        with GUIDE.open(encoding="utf-8", newline="") as stream:
            for line in stream:
                self.feed(line)
                if self.done:
                    if self.tag == "details" and not self.found_text:
                        raise ValueError(f"{self.value!r} is not an embedded text file.")
                    return "".join(self.parts)
        raise ValueError(f"No complete {self.tag} for {self.value!r}. Use --list for chapters.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--list", action="store_true", help="List chapter IDs and titles")
    group.add_argument("--file", metavar="PATH", help="Print one embedded text file by exact project path")
    group.add_argument("chapter", nargs="?", help="Print one chapter by ID")
    args = parser.parse_args()
    try:
        if args.file is not None:
            item = Extract("details", "data-path", args.file)
            text = item.read()
            sys.stdout.buffer.write(base64.b64decode(text, validate=True) if item.binary else text.encode("utf-8"))
        elif args.chapter:
            print(Extract("article", "id", args.chapter).read().strip())
            if args.chapter == "archive":
                print("Use --file PATH to read one embedded file, for example --file src/effects.rs.")
        else:
            state = json.loads(Extract("script", "id", "aiv-state").read())
            if args.list:
                for key, title in state["chapters"].items():
                    print(f"{key}\t{title}")
            else:
                brief(state)
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
